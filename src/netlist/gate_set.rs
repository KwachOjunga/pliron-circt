//! The cells of a library by the functions that they can compute.

use std::collections::{BTreeMap, HashMap};

use pliron::{
    builtin::op_interfaces::SymbolOpInterface, context::Context, linked_list::ContainsLinkedList,
    operation::Operation, value::Value,
};

use super::{CellClass, CellDefOp, LibraryOp, library::area};
use crate::{
    hw::ConstantOp,
    synth::{AndInvOp, Connection, MAX_NPN_INPUTS, NpnClass, NpnTransform, TruthTable},
};

/// The function of one output of a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryGate {
    pub cell: String,
    /// Which output, in the order of [`CellDefOp::outputs`].
    pub output: usize,
    /// How many outputs the cell has. The others are left open if only this one
    /// is needed.
    pub outputs: usize,
    pub area: f64,
    /// The inputs that the output depends on, by their number in
    /// [`CellDefOp::inputs`].
    pub inputs: Vec<usize>,
    /// The function of those inputs.
    pub function: TruthTable,
    transform: NpnTransform,
}

impl LibraryGate {
    /// How to connect the gate to compute a function of its class.
    pub(super) fn connect(&self, function: &NpnTransform) -> Connection {
        function.connect(&self.transform)
    }
}

/// A gate that can compute a function.
#[derive(Clone, Debug, PartialEq)]
pub struct Match<'a> {
    pub gate: &'a LibraryGate,
    /// For each of [`LibraryGate::inputs`], the input of the function that drives it.
    pub connection: Connection,
}

/// The gates of a library, by NPN class. The cheapest comes first.
#[derive(Clone, Debug, Default)]
pub struct GateSet {
    classes: Vec<Vec<LibraryGate>>,
    /// Every function that a gate can compute with inverters, by its number of
    /// inputs and its word: the class, and how it becomes the one that stands for it.
    /// A mapper looks up millions of functions, so this must not search.
    functions: HashMap<(usize, u64), (usize, NpnTransform)>,
    /// The cells that a mapper cannot choose by their function, and why.
    pub skipped: Vec<(String, Skipped)>,
}

/// Why a cell is not in a [`GateSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// The library says not to use it.
    DontUse,
    /// It has state, or no known function, or no inputs.
    Class(CellClass),
    /// An output depends on more than [`MAX_NPN_INPUTS`] inputs, or is constant.
    Function,
}

impl GateSet {
    /// Find the class of each output of each combinational cell and buffer.
    pub fn new(ctx: &Context, library: &LibraryOp) -> Self {
        let mut set = GateSet::default();
        let mut classes: BTreeMap<NpnClass, Vec<LibraryGate>> = BTreeMap::new();
        for def in library.cells(ctx) {
            let cell = def.get_symbol_name(ctx).to_string();
            match gates(ctx, &def, &cell) {
                Ok(gates) => {
                    for (class, gate) in gates {
                        classes.entry(class).or_default().push(gate);
                    }
                }
                Err(reason) => set.skipped.push((cell, reason)),
            }
        }
        for (class, mut gates) in classes {
            gates.sort_by(|a, b| {
                let key = |g: &LibraryGate| (g.outputs, g.cell.clone(), g.output);
                a.area.total_cmp(&b.area).then_with(|| key(a).cmp(&key(b)))
            });
            let (inputs, index) = (class.inputs(), set.classes.len());
            class.members(|word, transform| {
                let function = set.functions.entry((inputs, word));
                function.or_insert((index, transform));
            });
            set.classes.push(gates);
        }
        set
    }

    /// All gates that can compute `function`, with inverters where the
    /// connection says so. Every input must make a difference: see
    /// [`TruthTable::without_unused`].
    ///
    /// Each gate comes once, with one way to connect it. If the function is
    /// symmetrical there are others, which can be faster.
    pub fn matches(&self, function: &TruthTable) -> Vec<Match<'_>> {
        let Some((gates, transform)) = self.find(function) else {
            return vec![];
        };
        let found = gates.iter().map(|gate| Match {
            gate,
            connection: gate.connect(&transform),
        });
        found.collect()
    }

    /// The gates that can compute `function`, and how it becomes the one that stands
    /// for its class.
    pub(super) fn find(&self, function: &TruthTable) -> Option<(&[LibraryGate], NpnTransform)> {
        let key = (function.inputs(), function.as_word()?);
        let (class, transform) = self.functions.get(&key)?;
        Some((self.classes.get(*class)?, *transform))
    }

    /// The gates of each class, the cheapest first.
    pub(super) fn classes(&self) -> impl Iterator<Item = &[LibraryGate]> {
        self.classes.iter().map(Vec::as_slice)
    }

    /// The number of classes that have a gate.
    pub fn class_count(&self) -> usize {
        self.classes.len()
    }

    /// All gates, in no particular order.
    pub fn gates(&self) -> impl Iterator<Item = &LibraryGate> {
        self.classes.iter().flatten()
    }
}

fn gates(
    ctx: &Context,
    def: &CellDefOp,
    cell: &str,
) -> Result<Vec<(NpnClass, LibraryGate)>, Skipped> {
    if def.is_dont_use(ctx) {
        return Err(Skipped::DontUse);
    }
    let class = def.class(ctx).map_err(|_| Skipped::Function)?;
    if !matches!(class, CellClass::Combinational | CellClass::Buffer) {
        return Err(Skipped::Class(class));
    }
    let functions = def.truth_tables(ctx).ok_or(Skipped::Function)?;
    let outputs = functions.len();
    let gate = |(output, function): (usize, TruthTable)| {
        let (function, inputs) = function.without_unused();
        if inputs.is_empty() || inputs.len() > MAX_NPN_INPUTS {
            return None;
        }
        let (class, transform) = NpnClass::of(&function)?;
        let gate = LibraryGate {
            cell: cell.to_string(),
            output,
            outputs,
            area: area(ctx, def),
            inputs,
            function,
            transform,
        };
        Some((class, gate))
    };
    let gates: Option<Vec<_>> = functions.into_iter().enumerate().map(gate).collect();
    gates.ok_or(Skipped::Function)
}

impl CellDefOp {
    /// What the function region yields, as functions of its arguments: the
    /// outputs, or the next state of a flop. `None` without a region, or with
    /// more arguments than a [`TruthTable`] can have.
    pub fn truth_tables(&self, ctx: &Context) -> Option<Vec<TruthTable>> {
        let block = self.function(ctx)?;
        let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
        let count = arguments.len();
        let mut tables: HashMap<Value, TruthTable> = HashMap::new();
        for (i, argument) in arguments.into_iter().enumerate() {
            tables.insert(argument, TruthTable::variable(count, i)?);
        }
        for op in block.deref(ctx).iter(ctx) {
            if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
                let mut all = TruthTable::constant(count, true)?;
                for (value, inverted) in node.literals(ctx).ok()? {
                    let table = tables.get(&value)?;
                    all = if inverted {
                        all.and(&!table)?
                    } else {
                        all.and(table)?
                    };
                }
                tables.insert(node.result(ctx), all);
            } else if let Some(constant) = Operation::get_op::<ConstantOp>(op, ctx) {
                let value = !constant.get_attr_value(ctx)?.value().is_zero();
                tables.insert(constant.result(ctx), TruthTable::constant(count, value)?);
            }
        }
        let yielded = self.yielded(ctx);
        yielded.iter().map(|v| tables.get(v).cloned()).collect()
    }
}
