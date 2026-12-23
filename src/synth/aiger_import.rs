//! From an [`Aig`], such as one that ABC has written, to a module.

use std::collections::{HashMap, HashSet};

use pliron::{
    arg_err_noloc,
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    identifier::Identifier,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};

use super::{
    aiger::{Aig, AigLit, LatchInit},
    bit_blast::erase_unused_routing,
    builder::index_attr,
    ops::AndInvOp,
};
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::{ConstantOp, ModuleOp, ModuleType, OutputOp},
    seq::{ClockType, CompRegOp},
};

/// Make a module named `name` that computes what `aig` does, in
/// [`Form::StrictAig`](super::Form::StrictAig).
///
/// - Each AND is one node, also when it is redundant, so that
///   [`module_to_aig`](super::module_to_aig) gives the same graph again.
/// - Neighbours named `a[0]`, `a[1]` and so on, in this order, are the bits of
///   one port or register `a`. Any other input, output or latch is an `i1`.
/// - Characters that an [`Identifier`] cannot have become `_`. An input or
///   output without a name is `i` or `o` with its number. A port name that is
///   taken gets a number.
/// - Latches are `seq.compreg`s on a first port `clock`, which exists only if
///   there are latches.
///
/// A register has no value before the first clock edge that the IR knows of.
/// So a latch that starts at 0 or 1 is an error, and must be changed to
/// [`LatchInit::Unknown`] by a caller for whom that is right.
pub fn aig_to_module(ctx: &mut Context, aig: &Aig, name: Identifier) -> Result<ModuleOp> {
    if let Err(e) = aig.check() {
        return arg_err_noloc!(e);
    }
    let known = |l: &super::Latch| l.init != LatchInit::Unknown;
    if let Some(index) = aig.latches.iter().position(known) {
        return arg_err_noloc!(
            "latch {} has an initial value, which a register cannot have",
            index
        );
    }

    let mut used = HashSet::new();
    let has_clock = !aig.latches.is_empty();
    let clock_name = has_clock.then(|| unique(&mut used, "clock"));
    let input_names = aig.inputs.iter().map(Option::as_deref);
    let inputs = words(input_names, Some("i"), &mut used);
    let output_names = aig.outputs.iter().map(|o| o.name.as_deref());
    let outputs = words(output_names, Some("o"), &mut used);
    // The names of registers are only hints, and may be those of ports.
    let latch_names = aig.latches.iter().map(|l| l.name.as_deref());
    let registers = words(latch_names, None, &mut HashSet::new());

    let clock_ty: TypeHandle = ClockType::get(ctx).into();
    let mut ports: Vec<(&str, TypeHandle)> = Vec::new();
    ports.extend(clock_name.iter().map(|name| (name.as_str(), clock_ty)));
    ports.extend(inputs.iter().map(|w| (w.name.as_str(), int(ctx, w.width))));
    let signature = ModuleType::from_ports(ctx, &ports, &[])?;
    let module = ModuleOp::new(ctx, name, signature);
    let block = module.get_body(ctx);
    let mut args: Vec<Value> = block.deref(ctx).arguments().collect();

    let mut b = Importer {
        ctx,
        block,
        words: HashMap::new(),
        bits: HashMap::new(),
        inverted: HashMap::new(),
    };
    let clock = has_clock.then(|| args.remove(0));
    let mut var = 1u32;
    for (word, arg) in inputs.iter().zip(args) {
        b.add_word(&mut var, arg, word.width);
    }
    let mut regs = Vec::new();
    if let Some(clock) = clock {
        for word in &registers {
            // The body is a graph, so the registers can come first. Their
            // inputs are set when these exist.
            let ty = int(b.ctx, word.width);
            let stand_in = b.constant(false, word.width);
            let reg = CompRegOp::new(b.ctx, clock, stand_in, ty);
            let q = reg.result(b.ctx);
            if let Ok(name) = Identifier::try_from(word.name.as_str()) {
                q.set_name(b.ctx, Some(name));
            }
            b.append(&reg);
            b.add_word(&mut var, q, word.width);
            regs.push(reg);
        }
    }

    let i1 = int(b.ctx, 1);
    for [x, y] in &aig.ands {
        let mut literals = Vec::new();
        for lit in [x, y] {
            literals.push((b.variable(lit.var())?, lit.is_inverted()));
        }
        let node = AndInvOp::new(b.ctx, &literals, i1);
        b.append(&node);
        let v = node.result(b.ctx);
        b.bits.insert(var, v);
        var = var.saturating_add(1);
    }

    let mut nexts = aig.latches.iter().map(|l| l.next);
    for (reg, word) in regs.into_iter().zip(&registers) {
        let lits: Vec<AigLit> = nexts.by_ref().take(word.width as usize).collect();
        let next = b.word(&lits)?;
        Operation::replace_operand(reg.get_operation(), b.ctx, 1, next);
    }
    let mut lits = aig.outputs.iter().map(|o| o.lit);
    let mut results = Vec::new();
    for word in &outputs {
        let lits: Vec<AigLit> = lits.by_ref().take(word.width as usize).collect();
        results.push(b.word(&lits)?);
    }
    let output = OutputOp::new(b.ctx, results);
    b.append(&output);
    let names: Vec<&str> = outputs.iter().map(|w| w.name.as_str()).collect();
    module.declare_outputs(ctx, &names)?;
    // The bits that nothing reads, and the stand-ins.
    erase_unused_routing(ctx, block);
    Ok(module)
}

fn int(ctx: &Context, width: u32) -> TypeHandle {
    IntegerType::get(ctx, width, Signedness::Signless).into()
}

/// Neighbouring bits that make one port or register.
struct Word {
    /// Empty for a register without a name.
    name: String,
    width: u32,
}

/// Group bits by their names. `unnamed` begins the name of a bit without one.
fn words<'a>(
    names: impl Iterator<Item = Option<&'a str>>,
    unnamed: Option<&str>,
    used: &mut HashSet<String>,
) -> Vec<Word> {
    /// `a[k]` as `a` and `k`.
    fn split(name: &str) -> Option<(&str, u32)> {
        let (base, index) = name.strip_suffix(']')?.rsplit_once('[')?;
        let index: u32 = index.parse().ok()?;
        // Not `a[01]`, which is another name than `a[1]`.
        (name == format!("{base}[{index}]")).then_some((base, index))
    }
    let mut words: Vec<Word> = Vec::new();
    // The word that the next bit may belong to.
    let mut open: Option<&str> = None;
    for (position, name) in names.enumerate() {
        let part = name.and_then(split);
        if let (Some((base, index)), Some(open), Some(word)) = (part, open, words.last_mut())
            && base == open
            && index == word.width
        {
            word.width = word.width.saturating_add(1);
            continue;
        }
        open = part.filter(|(_, index)| *index == 0).map(|(base, _)| base);
        let name = match (open.or(name), unnamed) {
            (Some(name), _) => unique(used, name),
            (None, Some(prefix)) => unique(used, &format!("{prefix}{position}")),
            (None, None) => String::new(),
        };
        words.push(Word { name, width: 1 });
    }
    words
}

/// `name` as an identifier that is not in `used`, to which it is added.
fn unique(used: &mut HashSet<String>, name: &str) -> String {
    let legal = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut base: String = name.chars().map(legal).collect();
    if !Identifier::is_valid(&base) {
        base.insert(0, '_');
    }
    let mut name = base.clone();
    let mut n = 0usize;
    while !used.insert(name.clone()) {
        n = n.saturating_add(1);
        name = format!("{base}_{n}");
    }
    name
}

struct Importer<'a> {
    ctx: &'a mut Context,
    block: Ptr<BasicBlock>,
    /// The port or register that starts at a variable, and its width.
    words: HashMap<u32, (Value, u32)>,
    /// The value of each variable that has been used.
    bits: HashMap<u32, Value>,
    /// The inverse of each variable for which it was needed.
    inverted: HashMap<u32, Value>,
}

impl Importer<'_> {
    fn append(&self, op: &impl Op) {
        op.get_operation().insert_at_back(self.block, self.ctx);
    }

    /// The constant `value`, extended with zeros to `width` bits.
    fn constant(&mut self, value: bool, width: u32) -> Value {
        let ty = IntegerType::get(self.ctx, width, Signedness::Signless);
        let bits = APInt::from_u64(u64::from(value), awint::bw(width as usize));
        let op = ConstantOp::new(self.ctx, IntegerAttr::new(ty, bits));
        self.append(&op);
        op.result(self.ctx)
    }

    /// `v` holds the `width` variables from `var`, which is moved past them.
    fn add_word(&mut self, var: &mut u32, v: Value, width: u32) {
        self.words.insert(*var, (v, width));
        for index in 0..width {
            let mut bit = v;
            if width > 1 {
                let (low, i1) = (index_attr(self.ctx, index), int(self.ctx, 1));
                let extract = ExtractOp::new(self.ctx, v, low, i1);
                self.append(&extract);
                bit = extract.result(self.ctx);
            }
            self.bits.insert(*var, bit);
            *var = var.saturating_add(1);
        }
    }

    /// The value of the variable `var`.
    fn variable(&mut self, var: u32) -> Result<Value> {
        if let Some(v) = self.bits.get(&var) {
            return Ok(*v);
        }
        if var != 0 {
            return arg_err_noloc!("variable {} is used before it is defined", var);
        }
        let v = self.constant(false, 1);
        self.bits.insert(0, v);
        Ok(v)
    }

    /// The value of `lit`, with a node for the inversion.
    fn literal(&mut self, lit: AigLit) -> Result<Value> {
        if !lit.is_inverted() {
            return self.variable(lit.var());
        }
        if let Some(v) = self.inverted.get(&lit.var()) {
            return Ok(*v);
        }
        let v = if lit == AigLit::TRUE {
            self.constant(true, 1)
        } else {
            let x = self.variable(lit.var())?;
            let inverter = AndInvOp::inverter(self.ctx, x);
            self.append(&inverter);
            inverter.result(self.ctx)
        };
        self.inverted.insert(lit.var(), v);
        Ok(v)
    }

    /// The word with the bits `lits`, lowest first.
    fn word(&mut self, lits: &[AigLit]) -> Result<Value> {
        // A whole port or register needs no routing.
        if let Some(first) = lits.first()
            && let Some((v, width)) = self.words.get(&first.var())
            && *width as usize == lits.len()
            && (first.var()..)
                .zip(lits)
                .all(|(var, lit)| AigLit::new(var) == Some(*lit))
        {
            return Ok(*v);
        }
        // The first operand of a concat is the highest.
        let mut bits = Vec::new();
        for lit in lits.iter().rev() {
            bits.push(self.literal(*lit)?);
        }
        if let [bit] = bits.as_slice() {
            return Ok(*bit);
        }
        let ty = int(self.ctx, u32::try_from(bits.len()).unwrap_or(u32::MAX));
        let concat = ConcatOp::new(self.ctx, bits, ty);
        self.append(&concat);
        Ok(concat.result(self.ctx))
    }
}
