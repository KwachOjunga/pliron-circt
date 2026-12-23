//! Operations defined in the `seq` dialect.

use pliron::{
    builtin::{
        attributes::{BoolAttr, StringAttr},
        op_interfaces::{NOpdsInterface, NRegionsInterface, OneResultInterface},
    },
    common_traits::Verify,
    context::Context,
    derive::pliron_op,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use super::types::{ClockType, MemoryType, ResetType};
use crate::{attr_utils::required_attr, type_class::verify_data};

fn verify_clock(op: &Operation, ctx: &Context, index: usize) -> Result<()> {
    let expected: TypeHandle = ClockType::get(ctx).into();
    if op.get_operand(index).get_type(ctx) != expected {
        return verify_err!(op.loc(), "seq operand {} must have !seq.clock type", index);
    }
    Ok(())
}

fn verify_reset(op: &Operation, ctx: &Context, index: usize) -> Result<()> {
    let expected: TypeHandle = ResetType::get(ctx).into();
    if op.get_operand(index).get_type(ctx) != expected {
        return verify_err!(op.loc(), "seq operand {} must have !seq.reset type", index);
    }
    Ok(())
}

/// `i1`.
fn bit_type(ctx: &Context) -> TypeHandle {
    use pliron::builtin::types::{IntegerType, Signedness};
    IntegerType::get(ctx, 1, Signedness::Signless).into()
}

fn verify_i1(op: &Operation, ctx: &Context, index: usize) -> Result<()> {
    if op.get_operand(index).get_type(ctx) != bit_type(ctx) {
        return verify_err!(op.loc(), "seq operand {} must have i1 type", index);
    }
    Ok(())
}

fn verify_same_type(op: &Operation, ctx: &Context, lhs: usize, rhs: usize) -> Result<()> {
    if op.get_operand(lhs).get_type(ctx) != op.get_operand(rhs).get_type(ctx) {
        return verify_err!(
            op.loc(),
            "seq operands {} and {} must have the same type",
            lhs,
            rhs
        );
    }
    Ok(())
}

/// Number of address bits needed for `depth` entries: `ceil(log2(depth))`,
/// and at least 1 so that a one-entry memory still has an address port.
fn address_bits(depth: u64) -> u32 {
    let bits = u64::BITS.saturating_sub(depth.saturating_sub(1).leading_zeros());
    bits.max(1)
}

/// Check the operands every memory port shares: operand 1 is the memory and
/// operand 2 the address.
///
/// - The memory must be the result of a `seq.hlmem` in the same design, not
///   a port or any other value: a memory handle names one storage resource,
///   and only `seq.hlmem` creates one (audit H12).
/// - The address must be a signless integer of at least
///   `ceil(log2(depth))` bits. A wider address is allowed; addresses at or
///   above `depth` are out of bounds (see the `seq.hlmem` documentation).
fn verify_memory_port(op: &Operation, ctx: &Context, name: &str, depth: u64) -> Result<()> {
    let memory = op.get_operand(1);
    let from_hlmem = memory
        .defining_op()
        .is_some_and(|def| Operation::is_op::<HLMemOp>(def, ctx));
    if !from_hlmem {
        return verify_err!(
            op.loc(),
            "{} memory operand must be the result of a seq.hlmem",
            name
        );
    }
    let address_ty = op.get_operand(2).get_type(ctx);
    let width = address_ty
        .deref(ctx)
        .downcast_ref::<pliron::builtin::types::IntegerType>()
        .filter(|t| t.signedness() == pliron::builtin::types::Signedness::Signless)
        .map(|t| t.width());
    let Some(width) = width else {
        return verify_err!(op.loc(), "{} address must be a signless integer", name);
    };
    let needed = address_bits(depth);
    if width < needed {
        return verify_err!(
            op.loc(),
            "{} address has {} bits, but a depth of {} needs at least {}",
            name,
            width,
            depth,
            needed
        );
    }
    Ok(())
}

/// Whether `value` is a compile-time constant: built only from
/// `hw.constant` through bit-preserving `hw` ops (`bitcast`, `concat`,
/// `struct_create`, `array_create`). Without the `hw` dialect no constant
/// can be built, so the answer is always `false`.
#[cfg(feature = "hw")]
fn is_constant_value(ctx: &Context, value: Value) -> bool {
    use crate::hw::ops::{ArrayCreateOp, BitcastOp, ConcatOp, ConstantOp, StructCreateOp};
    let mut pending = vec![value];
    let mut seen = std::collections::HashSet::new();
    while let Some(v) = pending.pop() {
        let Some(def) = v.defining_op() else {
            return false; // a block argument (port) is not a constant
        };
        if !seen.insert(def) {
            continue;
        }
        if Operation::is_op::<ConstantOp>(def, ctx) {
            continue;
        }
        let composite = Operation::is_op::<BitcastOp>(def, ctx)
            || Operation::is_op::<ConcatOp>(def, ctx)
            || Operation::is_op::<StructCreateOp>(def, ctx)
            || Operation::is_op::<ArrayCreateOp>(def, ctx);
        if !composite {
            return false;
        }
        pending.extend(def.deref(ctx).operands());
    }
    true
}

#[cfg(not(feature = "hw"))]
fn is_constant_value(_ctx: &Context, _value: Value) -> bool {
    false
}

/// A register sampled on the active edge of `clock`.
///
/// The operation has one cycle of state: its result is the current stored
/// value, and `input` becomes the stored value at the active clock edge.
#[pliron_op(
    name = "seq.compreg",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<2>],
)]
pub struct CompRegOp;

impl Verify for CompRegOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_clock(&op, ctx, 0)?;
        if op.get_operand(1).get_type(ctx) != op.get_result(0).get_type(ctx) {
            return verify_err!(
                op.loc(),
                "seq.compreg input and result must have the same type"
            );
        }
        // Only data is registered: not clocks, resets or memory handles.
        verify_data(
            &op,
            ctx,
            op.get_operand(1).get_type(ctx),
            "seq.compreg input",
        )?;
        Ok(())
    }
}

impl CompRegOp {
    /// Create a register with operands `(clock, input)` and result `result_ty`.
    pub fn new(ctx: &mut Context, clock: Value, input: Value, result_ty: TypeHandle) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![result_ty],
            vec![clock, input],
            vec![],
            0,
        );
        CompRegOp { op }
    }

    /// Get the register's current-value result.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// Get the clock input.
    pub fn clock(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(0)
    }

    /// Get the next-state input.
    pub fn input(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(1)
    }
}

/// A register with explicit reset behavior.
///
/// Operands are `(clock, input, reset, reset_value)`. At the active clock
/// edge, reset has priority over input; the reset value is loaded when reset
/// is asserted. The `is_async_reset` attribute distinguishes an immediate
/// reset from one sampled at the clock edge, and `reset_polarity` records the
/// external reset convention for lowering.
#[pliron_op(
    name = "seq.firreg",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<4>],
    attributes = (is_async_reset: BoolAttr, reset_polarity: StringAttr),
)]
pub struct FirRegOp;

impl Verify for FirRegOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_clock(&op, ctx, 0)?;
        verify_reset(&op, ctx, 2)?;
        verify_same_type(&op, ctx, 1, 3)?;
        if op.get_operand(1).get_type(ctx) != op.get_result(0).get_type(ctx) {
            return verify_err!(
                op.loc(),
                "seq.firreg input and result must have the same type"
            );
        }
        // Only data is registered: not clocks, resets or memory handles.
        verify_data(
            &op,
            ctx,
            op.get_operand(1).get_type(ctx),
            "seq.firreg input",
        )?;
        let Some(is_async) = self
            .get_attr_is_async_reset(ctx)
            .map(|a| bool::from(a.clone()))
        else {
            return verify_err!(op.loc(), "seq.firreg requires is_async_reset");
        };
        // An asynchronous reset loads reset_value at any instant, not at a
        // clock edge, so the value must not depend on the design's state.
        // Synthesis maps it to the set/clear pins of a flop, which need a
        // constant.
        if is_async && !is_constant_value(ctx, op.get_operand(3)) {
            return verify_err!(
                op.loc(),
                "seq.firreg with an asynchronous reset requires a constant reset_value"
            );
        }
        let Some(polarity_attr) = self.get_attr_reset_polarity(ctx) else {
            return verify_err!(op.loc(), "seq.firreg requires reset_polarity");
        };
        let polarity = polarity_attr.as_ref();
        if polarity != "active_high" && polarity != "active_low" {
            return verify_err!(
                op.loc(),
                "seq.firreg reset_polarity must be active_high or active_low"
            );
        }
        Ok(())
    }
}

impl FirRegOp {
    #[allow(clippy::too_many_arguments)]
    /// Create a resettable register with explicit reset policy attributes.
    pub fn new(
        ctx: &mut Context,
        clock: Value,
        input: Value,
        reset: Value,
        reset_value: Value,
        result_ty: TypeHandle,
        is_async_reset: bool,
        reset_polarity: impl Into<StringAttr>,
    ) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![result_ty],
            vec![clock, input, reset, reset_value],
            vec![],
            0,
        );
        let reg = FirRegOp { op };
        reg.set_attr_is_async_reset(ctx, is_async_reset.into());
        reg.set_attr_reset_polarity(ctx, reset_polarity.into());
        reg
    }

    /// Get the current register value.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// Get the register clock.
    pub fn clock(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(0)
    }

    /// Get the next-state input.
    pub fn input(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(1)
    }

    /// Get the reset signal.
    pub fn reset(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(2)
    }

    /// Get the value loaded by reset.
    pub fn reset_value(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(3)
    }

    /// Whether reset is asynchronous.
    pub fn is_async_reset(&self, ctx: &Context) -> Result<bool> {
        let attr: BoolAttr = required_attr(
            self,
            ctx,
            self.get_attr_is_async_reset(ctx),
            "is_async_reset",
        )?;
        Ok(attr.into())
    }

    /// Get the reset polarity attribute.
    pub fn reset_polarity(&self, ctx: &Context) -> Result<StringAttr> {
        required_attr(
            self,
            ctx,
            self.get_attr_reset_polarity(ctx),
            "reset_polarity",
        )
    }
}

/// A glitch-safe clock gate.
///
/// The enable is sampled while the input clock is inactive; the result keeps
/// the input clock's identity while suppressing disabled active edges.
#[pliron_op(
    name = "seq.clock_gate",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<2>],
)]
pub struct ClockGateOp;

impl Verify for ClockGateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_clock(&op, ctx, 0)?;
        verify_i1(&op, ctx, 1)?;
        if op.get_result(0).get_type(ctx) != op.get_operand(0).get_type(ctx) {
            return verify_err!(op.loc(), "seq.clock_gate result must have !seq.clock type");
        }
        Ok(())
    }
}

impl ClockGateOp {
    /// Create a gated clock from `(clock, enable)`.
    pub fn new(ctx: &mut Context, clock: Value, enable: Value, clock_ty: TypeHandle) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![clock_ty],
            vec![clock, enable],
            vec![],
            0,
        );
        ClockGateOp { op }
    }

    /// Get the gated clock result.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }
}

/// The level of a reset, as data: 1 while the net is high.
///
/// The result is the same net under another type, so this makes no hardware
/// and takes no time. It says nothing about polarity: whether a high net means
/// that the reset is active depends on who reads it. Logic that reads a reset
/// needs this, for example a synchronous reset that becomes a multiplexer.
#[pliron_op(
    name = "seq.from_reset",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<1>],
)]
pub struct FromResetOp;

impl Verify for FromResetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_reset(&op, ctx, 0)?;
        if op.get_result(0).get_type(ctx) != bit_type(ctx) {
            return verify_err!(op.loc(), "seq.from_reset result must have i1 type");
        }
        Ok(())
    }
}

impl FromResetOp {
    /// Read the level of `reset`.
    pub fn new(ctx: &mut Context, reset: Value) -> Self {
        let ty = bit_type(ctx);
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, vec![ty], vec![reset], vec![], 0);
        FromResetOp { op }
    }

    /// The level, an `i1`.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }
}

/// Use an `i1` net as a reset. The reverse of [`FromResetOp`], and no hardware
/// either.
///
/// An asynchronous reset acts at any instant, so a glitch on it can reset a
/// register. Whoever makes a reset out of logic promises that it has none that
/// matter. A single inverter on a reset, for its polarity, adds none.
#[pliron_op(
    name = "seq.to_reset",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<1>],
)]
pub struct ToResetOp;

impl Verify for ToResetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_i1(&op, ctx, 0)?;
        let reset: TypeHandle = ResetType::get(ctx).into();
        if op.get_result(0).get_type(ctx) != reset {
            return verify_err!(op.loc(), "seq.to_reset result must have !seq.reset type");
        }
        Ok(())
    }
}

impl ToResetOp {
    /// Use `level`, an `i1`, as a reset.
    pub fn new(ctx: &mut Context, level: Value) -> Self {
        let ty = ResetType::get(ctx).into();
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, vec![ty], vec![level], vec![], 0);
        ToResetOp { op }
    }

    /// The reset.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }
}

/// Declares a high-level synchronous memory resource.
///
/// The result is a `!seq.mem<depth x element_type>` handle. Keeping the
/// handle abstract allows later lowering to choose an implementation without
/// changing the memory's addressability or stored value type.
///
/// Two attributes say what happens when ports meet at one word on one clock
/// edge:
/// - `read_during_write`: a read gets the word from before the edge
///   (`read-first`) or after it (`write-first`), or it is `undefined`.
/// - `write_conflict`: of several enabled writes, the last one in the block is
///   stored (`last-wins`), or the bits on which they differ are `undefined`.
#[pliron_op(
    name = "seq.hlmem",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<0>],
    attributes = (read_during_write: StringAttr, write_conflict: StringAttr),
)]
pub struct HLMemOp;

impl Verify for HLMemOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let memory = op
            .get_result(0)
            .get_type(ctx)
            .deref(ctx)
            .downcast_ref::<MemoryType>()
            .is_some();
        if !memory {
            return verify_err!(op.loc(), "seq.hlmem result must have !seq.mem type");
        }
        let element_ty = op
            .get_result(0)
            .get_type(ctx)
            .deref(ctx)
            .downcast_ref::<MemoryType>()
            .map(|m| m.element_type());
        if let Some(element_ty) = element_ty {
            verify_data(&op, ctx, element_ty, "seq.hlmem element type")?;
        }
        let depth = op
            .get_result(0)
            .get_type(ctx)
            .deref(ctx)
            .downcast_ref::<MemoryType>()
            .map_or(0, |m| m.depth());
        if depth == 0 {
            return verify_err!(op.loc(), "seq.hlmem depth must be positive");
        }
        let Some(policy_attr) = self.get_attr_read_during_write(ctx) else {
            return verify_err!(op.loc(), "seq.hlmem requires read_during_write");
        };
        let policy = policy_attr.as_ref();
        if policy != "read-first" && policy != "write-first" && policy != "undefined" {
            return verify_err!(
                op.loc(),
                "seq.hlmem read_during_write must be read-first, write-first, or undefined"
            );
        }
        let Some(policy_attr) = self.get_attr_write_conflict(ctx) else {
            return verify_err!(op.loc(), "seq.hlmem requires write_conflict");
        };
        let policy = policy_attr.as_ref();
        if policy != "last-wins" && policy != "undefined" {
            return verify_err!(
                op.loc(),
                "seq.hlmem write_conflict must be last-wins or undefined"
            );
        }
        Ok(())
    }
}

impl HLMemOp {
    /// Create a memory with a read-during-write policy of `read-first`,
    /// `write-first`, or `undefined`. Its write-conflict policy is
    /// `undefined`, until
    /// [`set_write_conflict`](Self::set_write_conflict) changes it.
    pub fn new(
        ctx: &mut Context,
        memory_ty: TypeHandle,
        read_during_write: impl Into<StringAttr>,
    ) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![memory_ty],
            vec![],
            vec![],
            0,
        );
        let memory = HLMemOp { op };
        memory.set_attr_read_during_write(ctx, read_during_write.into());
        memory.set_write_conflict(ctx, "undefined");
        memory
    }

    /// Set the write-conflict policy: `last-wins` or `undefined`.
    pub fn set_write_conflict(&self, ctx: &Context, write_conflict: impl Into<StringAttr>) {
        self.set_attr_write_conflict(ctx, write_conflict.into());
    }

    /// Get the write-conflict policy.
    pub fn write_conflict(&self, ctx: &Context) -> Result<StringAttr> {
        required_attr(
            self,
            ctx,
            self.get_attr_write_conflict(ctx),
            "write_conflict",
        )
    }

    /// Get the memory handle.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// Get the read-during-write policy.
    pub fn read_during_write(&self, ctx: &Context) -> Result<StringAttr> {
        required_attr(
            self,
            ctx,
            self.get_attr_read_during_write(ctx),
            "read_during_write",
        )
    }
}

/// Synchronous one-cycle memory read.
///
/// Operands are `(clock, memory, address)`. The address is sampled on the
/// active edge and the result is the addressed word after one cycle.
#[pliron_op(
    name = "seq.hlmem_read",
    format,
    interfaces = [NRegionsInterface<0>, OneResultInterface, NOpdsInterface<3>],
)]
pub struct HLMemReadOp;

impl Verify for HLMemReadOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_clock(&op, ctx, 0)?;
        let memory_type = op.get_operand(1).get_type(ctx);
        let memory_type_ref = memory_type.deref(ctx);
        let Some(memory) = memory_type_ref.downcast_ref::<MemoryType>() else {
            return verify_err!(
                op.loc(),
                "seq.hlmem_read memory operand must have !seq.mem type"
            );
        };
        if memory.element_type() != op.get_result(0).get_type(ctx) {
            return verify_err!(
                op.loc(),
                "seq.hlmem_read result must match the memory element type"
            );
        }
        verify_memory_port(&op, ctx, "seq.hlmem_read", memory.depth())
    }
}

impl HLMemReadOp {
    pub fn new(
        ctx: &mut Context,
        clock: Value,
        memory: Value,
        address: Value,
        element_ty: TypeHandle,
    ) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![element_ty],
            vec![clock, memory, address],
            vec![],
            0,
        );
        HLMemReadOp { op }
    }

    /// Get the registered read data result.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// Get the clock operand.
    pub fn clock(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(0)
    }
    /// Get the memory operand.
    pub fn memory(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(1)
    }
    /// Get the address operand.
    pub fn address(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(2)
    }
}

/// Synchronous memory write.
///
/// Operands are `(clock, memory, address, data, enable)`. A write commits on
/// the active edge only when `enable` is asserted.
#[pliron_op(
    name = "seq.hlmem_write",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<5>],
)]
pub struct HLMemWriteOp;

impl Verify for HLMemWriteOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        verify_clock(&op, ctx, 0)?;
        verify_i1(&op, ctx, 4)?;
        let memory_type = op.get_operand(1).get_type(ctx);
        let memory_type_ref = memory_type.deref(ctx);
        let memory = match memory_type_ref.downcast_ref::<MemoryType>() {
            Some(memory) => memory,
            None => {
                return verify_err!(
                    op.loc(),
                    "seq.hlmem_write memory operand must have !seq.mem type"
                );
            }
        };
        if memory.element_type() != op.get_operand(3).get_type(ctx) {
            return verify_err!(
                op.loc(),
                "seq.hlmem_write data must match the memory element type"
            );
        }
        verify_memory_port(&op, ctx, "seq.hlmem_write", memory.depth())
    }
}

impl HLMemWriteOp {
    /// Create an enabled synchronous write.
    pub fn new(
        ctx: &mut Context,
        clock: Value,
        memory: Value,
        address: Value,
        data: Value,
        enable: Value,
    ) -> Self {
        let op = Operation::new(
            ctx,
            Self::get_concrete_op_info(),
            vec![],
            vec![clock, memory, address, data, enable],
            vec![],
            0,
        );
        HLMemWriteOp { op }
    }

    /// Get the clock operand.
    pub fn clock(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(0)
    }
    /// Get the memory operand.
    pub fn memory(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(1)
    }
    /// Get the address operand.
    pub fn address(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(2)
    }
    /// Get the data operand.
    pub fn data(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(3)
    }
    /// Get the enable operand.
    pub fn enable(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_operand(4)
    }
}

/// Register all `seq` operations in [Context].
pub fn register(ctx: &mut Context) {
    CompRegOp::register(ctx);
    FirRegOp::register(ctx);
    ClockGateOp::register(ctx);
    FromResetOp::register(ctx);
    ToResetOp::register(ctx);
    HLMemOp::register(ctx);
    HLMemReadOp::register(ctx);
    HLMemWriteOp::register(ctx);
}

// -----------------------------------------------------------------------------
// State boundaries (src/state_boundary.rs)
// -----------------------------------------------------------------------------

use crate::state_boundary::StateBoundaryInterface;
use pliron::derive::op_interface_impl;

/// A register's output is its stored value, so no operand reaches the result
/// combinationally.
#[op_interface_impl]
impl StateBoundaryInterface for CompRegOp {
    fn breaks_path(&self, _ctx: &Context, _index: usize) -> bool {
        true
    }
}

/// With a synchronous reset every operand is sampled at the clock edge. With
/// an asynchronous reset, the reset (operand 2) and the reset value (operand
/// 3) reach the output while reset is asserted, so they do not break the path.
#[op_interface_impl]
impl StateBoundaryInterface for FirRegOp {
    fn breaks_path(&self, ctx: &Context, index: usize) -> bool {
        // If the attribute is missing the verifier reports it. Treating the
        // reset as asynchronous here keeps the cycle check conservative.
        let is_async = self.is_async_reset(ctx).unwrap_or(true);
        !(is_async && (index == 2 || index == 3))
    }
}

/// The read data is registered: it appears one cycle after the address.
#[op_interface_impl]
impl StateBoundaryInterface for HLMemReadOp {
    fn breaks_path(&self, _ctx: &Context, _index: usize) -> bool {
        true
    }
}
