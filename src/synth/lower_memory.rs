//! Lowering of `seq.hlmem` to registers, or to an instance of a macro
//! (`docs/synth_dialect.md`, "Memories").

use awint::bw;
use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
    verify_err, verify_error,
};

use super::builder::{Builder, index_attr};
use crate::{
    comb::{AndOp, ExtractOp, ICmpOp, ICmpPredicate, MuxOp, types::get_integer_width},
    hw::ConstantOp,
    seq::{CompRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType},
};

/// The most words a memory can have to be built out of registers. A deeper
/// one would take minutes to build and has no place in standard cells.
pub const MAX_REGISTER_WORDS: u64 = 1 << 16;

/// The ports of one memory, in the order of the block.
struct Ports {
    reads: Vec<HLMemReadOp>,
    writes: Vec<HLMemWriteOp>,
}

/// Replace every memory in `block` by registers, `comb` logic that selects
/// the word to write, and `comb` multiplexers that select the word to read.
/// Returns the number of memories replaced.
///
/// Each word is a `seq.compreg`. Every read port keeps its one cycle of
/// latency. The policies of the memory are implemented as follows:
/// - `read-first` reads the registers. `write-first` reads their next values,
///   so it also forwards the write that wins a conflict.
/// - `last-wins` gives the last enabled write in the block priority.
/// - `undefined` policies become `read-first` and `last-wins`.
/// - A write out of bounds matches no word. A read out of bounds gives some
///   word of the memory.
///
/// All write ports of a memory must have the same clock, and with
/// `write-first` so must its read ports. Clocks are compared as values, so
/// [`remove_wires`](super::remove_wires) must run first if they pass through
/// wires. A memory has at most [`MAX_REGISTER_WORDS`] words. If a memory does
/// not meet these conditions the result is an error, and that memory and the
/// ones after it are left as they are.
///
/// The block must verify. Use [`lower_comb`](super::lower_comb) afterwards to
/// reach [`Form::Synth`](super::Form::Synth).
pub fn lower_memories(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    let memories = memories(ctx, block);
    for memory in &memories {
        lower_to_registers(ctx, block, memory)?;
    }
    Ok(memories.len())
}

fn memories(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<HLMemOp> {
    let ops = block.deref(ctx).iter(ctx);
    ops.filter_map(|op| Operation::get_op::<HLMemOp>(op, ctx))
        .collect()
}

fn ports(ctx: &Context, block: Ptr<BasicBlock>, memory: &HLMemOp) -> Ports {
    let handle = memory.result(ctx);
    let mut ports = Ports {
        reads: Vec::new(),
        writes: Vec::new(),
    };
    for op in block.deref(ctx).iter(ctx) {
        if let Some(read) = Operation::get_op::<HLMemReadOp>(op, ctx)
            && read.memory(ctx) == handle
        {
            ports.reads.push(read);
        } else if let Some(write) = Operation::get_op::<HLMemWriteOp>(op, ctx)
            && write.memory(ctx) == handle
        {
            ports.writes.push(write);
        }
    }
    ports
}

/// The depth and the element type of `memory`.
fn shape(ctx: &Context, memory: &HLMemOp) -> Result<(u64, TypeHandle)> {
    let ty = memory.result(ctx).get_type(ctx);
    let ty = ty.deref(ctx);
    let ty = ty.downcast_ref::<MemoryType>().ok_or_else(|| {
        verify_error!(memory.loc(ctx), "seq.hlmem result must have !seq.mem type")
    })?;
    Ok((ty.depth(), ty.element_type()))
}

/// Fail unless registers can implement `memory`.
fn check_registers(ctx: &Context, memory: &HLMemOp, ports: &Ports, depth: u64) -> Result<()> {
    if depth > MAX_REGISTER_WORDS {
        return verify_err!(
            memory.loc(ctx),
            "a memory of {} words is too deep for registers (at most {})",
            depth,
            MAX_REGISTER_WORDS
        );
    }
    let Some(clock) = ports.writes.first().map(|w| w.clock(ctx)) else {
        return Ok(());
    };
    if ports.writes.iter().any(|w| w.clock(ctx) != clock) {
        return verify_err!(
            memory.loc(ctx),
            "a memory written on two clocks cannot be built out of registers"
        );
    }
    if is_write_first(ctx, memory)? && ports.reads.iter().any(|r| r.clock(ctx) != clock) {
        return verify_err!(
            memory.loc(ctx),
            "a write-first memory read on another clock than it is written on cannot be built \
             out of registers"
        );
    }
    Ok(())
}

fn is_write_first(ctx: &Context, memory: &HLMemOp) -> Result<bool> {
    Ok(String::from(memory.read_during_write(ctx)?) == "write-first")
}

fn lower_to_registers(ctx: &mut Context, block: Ptr<BasicBlock>, memory: &HLMemOp) -> Result<()> {
    let (depth, element) = shape(ctx, memory)?;
    let ports = ports(ctx, block, memory);
    check_registers(ctx, memory, &ports, depth)?;
    let write_first = is_write_first(ctx, memory)?;

    // Without a read port the contents are not observable.
    if !ports.reads.is_empty() {
        let mut b = Builder {
            loc: memory.loc(ctx),
            at: memory.get_operation(),
            options: Default::default(),
            ctx,
        };
        let (words, next) = b.words(&ports, depth, element)?;
        for read in &ports.reads {
            b.loc = read.loc(b.ctx);
            let (clock, address) = (read.clock(b.ctx), read.address(b.ctx));
            let from = if write_first { &next } else { &words };
            let word = b.select(from.clone(), address, element)?;
            let data = CompRegOp::new(b.ctx, clock, word, element);
            let data = b.insert(&data);
            read.result(b.ctx).replace_all_uses_with(b.ctx, &data);
        }
    }
    erase(ctx, memory, &ports);
    Ok(())
}

fn erase(ctx: &mut Context, memory: &HLMemOp, ports: &Ports) {
    let reads = ports.reads.iter().map(Op::get_operation);
    let writes = ports.writes.iter().map(Op::get_operation);
    for op in reads.chain(writes) {
        Operation::erase(op, ctx);
    }
    Operation::erase(memory.get_operation(), ctx);
}

impl Builder<'_> {
    /// The word registers and their next values.
    fn words(
        &mut self,
        ports: &Ports,
        depth: u64,
        element: TypeHandle,
    ) -> Result<(Vec<Value>, Vec<Value>)> {
        let mut words = Vec::new();
        let mut next_words = Vec::new();
        let memory_loc = self.loc.clone();
        for index in 0..depth {
            self.loc = memory_loc.clone();
            // The register feeds itself, so its input is set below. Any value
            // of the right type can stand in until then.
            let (clock, stand_in) = match (ports.writes.first(), ports.reads.first()) {
                (Some(w), _) => (w.clock(self.ctx), w.data(self.ctx)),
                (None, Some(r)) => (r.clock(self.ctx), r.result(self.ctx)),
                (None, None) => break,
            };
            let register = CompRegOp::new(self.ctx, clock, stand_in, element);
            let word = self.insert(&register);
            let mut next = word;
            for write in &ports.writes {
                self.loc = write.loc(self.ctx);
                let hit = self.hit(write, index)?;
                let data = write.data(self.ctx);
                let mux = MuxOp::new(self.ctx, hit, data, next, element);
                next = self.insert(&mux);
            }
            Operation::replace_operand(register.get_operation(), self.ctx, 1, next);
            words.push(word);
            next_words.push(next);
        }
        Ok((words, next_words))
    }

    /// Whether `write` stores into word `index`. The whole address is
    /// compared, so an address out of bounds stores nothing.
    fn hit(&mut self, write: &HLMemWriteOp, index: u64) -> Result<Value> {
        let address = write.address(self.ctx);
        let width = get_integer_width(self.ctx, address.get_type(self.ctx))?;
        let ty = IntegerType::get(self.ctx, width, Signedness::Signless);
        let bits = APInt::from_u64(index, bw(width as usize));
        let constant = ConstantOp::new(self.ctx, IntegerAttr::new(ty, bits));
        let constant = self.insert(&constant);
        let i1: TypeHandle = IntegerType::get(self.ctx, 1, Signedness::Signless).into();
        let equal = ICmpOp::new(self.ctx, ICmpPredicate::EQ, address, constant, i1);
        let equal = self.insert(&equal);
        let hit = AndOp::new(self.ctx, vec![write.enable(self.ctx), equal], i1);
        Ok(self.insert(&hit))
    }

    /// The word at `address`: a tree of multiplexers, with one row for each
    /// address bit that is needed. Higher address bits are ignored, and an
    /// odd word out is passed on, so any address gives some word.
    fn select(&mut self, mut words: Vec<Value>, address: Value, ty: TypeHandle) -> Result<Value> {
        let i1: TypeHandle = IntegerType::get(self.ctx, 1, Signedness::Signless).into();
        let width = get_integer_width(self.ctx, address.get_type(self.ctx))?;
        for low in 0..width {
            if words.len() <= 1 {
                break;
            }
            let bit = if width == 1 {
                address
            } else {
                let low = index_attr(self.ctx, low);
                let extract = ExtractOp::new(self.ctx, address, low, i1);
                self.insert(&extract)
            };
            let mut row = Vec::new();
            for pair in words.chunks(2) {
                row.push(match *pair {
                    [even, odd] => {
                        let mux = MuxOp::new(self.ctx, bit, odd, even, ty);
                        self.insert(&mux)
                    }
                    _ => match pair.first() {
                        Some(last) => *last,
                        None => continue,
                    },
                });
            }
            words = row;
        }
        match words[..] {
            [word] => Ok(word),
            _ => verify_err!(
                self.loc.clone(),
                "the address of a memory port is too narrow for the memory"
            ),
        }
    }
}
