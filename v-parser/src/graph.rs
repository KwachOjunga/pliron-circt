//! The elaborated design, as plain data.
//!
//! Elaboration (pass 6) turns each module specialization into a [`Spec`]: a
//! dataflow graph of 2-state bit-vector operations, plus variables with one
//! driver each, registers, memories and instances. Every width is explicit
//! and every operation has exactly the meaning of the `comb` / `seq` op it
//! becomes. Pass 7 is a direct translation of this graph into IR.
//!
//! Nothing here mentions `pliron::context::Context`. Constants use pliron's
//! `APInt`, which is plain arbitrary-width data.

use crate::plan::SourceSpan as Span;
use pliron::utils::apint::APInt;
use std::num::NonZero;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VarId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortId(pub u32);

/// `comb.icmp` predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pred {
    Eq,
    Ne,
    Ult,
    Ule,
    Ugt,
    Uge,
    Slt,
    Sle,
    Sgt,
    Sge,
}

impl Pred {
    pub fn name(self) -> &'static str {
        match self {
            Pred::Eq => "eq",
            Pred::Ne => "ne",
            Pred::Ult => "ult",
            Pred::Ule => "ule",
            Pred::Ugt => "ugt",
            Pred::Uge => "uge",
            Pred::Slt => "slt",
            Pred::Sle => "sle",
            Pred::Sgt => "sgt",
            Pred::Sge => "sge",
        }
    }
}

/// One operation. Operand widths follow the `comb` op contracts.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// `hw.constant`. `x_assumed` marks a value chosen for a source `x`.
    Const {
        value: APInt,
        x_assumed: bool,
    },
    /// The current value of a variable.
    Var(VarId),
    /// The data output of a synchronous memory read port: the addressed word
    /// as of the previous clock edge.
    MemRead(PortId),
    Add(NodeId, NodeId),
    Sub(NodeId, NodeId),
    Mul(NodeId, NodeId),
    DivU(NodeId, NodeId),
    DivS(NodeId, NodeId),
    ModU(NodeId, NodeId),
    ModS(NodeId, NodeId),
    And(Vec<NodeId>),
    Or(Vec<NodeId>),
    Xor(Vec<NodeId>),
    Not(NodeId),
    Neg(NodeId),
    /// The amount has the same width as the value.
    Shl(NodeId, NodeId),
    ShrU(NodeId, NodeId),
    ShrS(NodeId, NodeId),
    Icmp(Pred, NodeId, NodeId),
    Mux(NodeId, NodeId, NodeId),
    /// First operand is the most significant.
    Concat(Vec<NodeId>),
    /// Bits `[lo + width - 1 : lo]`.
    Extract(NodeId, u32),
    Replicate(NodeId, u32),
    /// `comb.all`
    RedAnd(NodeId),
    /// `comb.any`
    RedOr(NodeId),
    /// `comb.parity`
    Parity(NodeId),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub op: Op,
    pub width: u32,
    pub span: Span,
}

/// Width helper: panics only on a zero width, which the elaborator never
/// creates (FE703 rejects it first).
pub fn nz(w: u32) -> NonZero<usize> {
    NonZero::new(w as usize).expect("zero width")
}

/// Bits of `v`, least significant first.
pub fn bits_of(v: &APInt) -> Vec<bool> {
    let w = v.bw();
    let mut buf = vec![0u8; w.div_ceil(8)];
    v.to_u8_slice(&mut buf);
    (0..w).map(|i| (buf[i / 8] >> (i % 8)) & 1 == 1).collect()
}

/// An `APInt` from bits, least significant first.
pub fn from_bits(bits: &[bool]) -> APInt {
    let w = bits.len().max(1);
    let mut buf = vec![0u8; w.div_ceil(8)];
    for (i, b) in bits.iter().enumerate() {
        if *b {
            buf[i / 8] |= 1 << (i % 8);
        }
    }
    APInt::from_u8_slice(&buf, NonZero::new(w).expect("w >= 1"))
}

pub fn konst_u64(v: u64, w: u32) -> APInt {
    APInt::from_u64(v, nz(w))
}

/// `v` as a `u64` if it fits.
pub fn to_u64_checked(v: &APInt) -> Option<u64> {
    let bits = bits_of(v);
    if bits.iter().skip(64).any(|b| *b) {
        return None;
    }
    Some(v.zext(nz(v.bw().max(64) as u32)).to_u64())
}

/// `v` read as a signed number, if it fits in an `i64`.
pub fn to_i64_checked(v: &APInt) -> Option<i64> {
    let bits = bits_of(v);
    let w = bits.len();
    let neg = bits[w - 1];
    if w > 64 && bits[63..].iter().any(|b| *b != neg) {
        return None;
    }
    let ext = v.sext(nz(64.max(w as u32)));
    Some(ext.to_i64())
}

/// Shift with an amount of any width (saturating when the amount is at least
/// the value width), as `comb` defines it.
fn shift(v: &APInt, amt: &APInt, kind: u8) -> APInt {
    let w = v.bw();
    let amount = to_u64_checked(amt).unwrap_or(u64::MAX);
    let a = if amount >= w as u64 { w as u64 } else { amount };
    // Shift by `a` at a width that can hold it.
    let a_w = if a == w as u64 {
        // Every bit leaves: compute directly.
        return match kind {
            0 | 1 => APInt::zero(nz(w as u32)),
            _ => {
                if bits_of(v)[w - 1] {
                    from_bits(&vec![true; w])
                } else {
                    APInt::zero(nz(w as u32))
                }
            }
        };
    } else {
        APInt::from_u64(a, nz(w as u32))
    };
    match kind {
        0 => v.shl(&a_w),
        1 => v.lshr(&a_w),
        _ => v.ashr(&a_w),
    }
}

/// The dataflow graph of one specialization. Creating a node folds it when
/// every operand is constant, so constant expressions (parameters, genvars,
/// widths) come out as single `Const` nodes.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
}

impl Graph {
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub fn width(&self, id: NodeId) -> u32 {
        self.node(id).width
    }

    pub fn as_const(&self, id: NodeId) -> Option<&APInt> {
        match &self.node(id).op {
            Op::Const { value, .. } => Some(value),
            _ => None,
        }
    }

    fn push(&mut self, op: Op, width: u32, span: Span) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { op, width, span });
        id
    }

    pub fn konst(&mut self, value: APInt, span: Span) -> NodeId {
        let w = value.bw() as u32;
        self.push(
            Op::Const {
                value,
                x_assumed: false,
            },
            w,
            span,
        )
    }

    pub fn konst_x(&mut self, value: APInt, x_assumed: bool, span: Span) -> NodeId {
        let w = value.bw() as u32;
        self.push(Op::Const { value, x_assumed }, w, span)
    }

    pub fn zero(&mut self, w: u32, span: Span) -> NodeId {
        self.konst(APInt::zero(nz(w)), span)
    }

    pub fn ones(&mut self, w: u32, span: Span) -> NodeId {
        self.konst(from_bits(&vec![true; w as usize]), span)
    }

    pub fn u64(&mut self, v: u64, w: u32, span: Span) -> NodeId {
        self.konst(konst_u64(v, w), span)
    }

    pub fn var(&mut self, v: VarId, w: u32, span: Span) -> NodeId {
        self.push(Op::Var(v), w, span)
    }

    pub fn mem_read(&mut self, p: PortId, w: u32, span: Span) -> NodeId {
        self.push(Op::MemRead(p), w, span)
    }

    fn consts2(&self, a: NodeId, b: NodeId) -> Option<(APInt, APInt)> {
        Some((self.as_const(a)?.clone(), self.as_const(b)?.clone()))
    }

    pub fn binary(
        &mut self,
        op: fn(NodeId, NodeId) -> Op,
        a: NodeId,
        b: NodeId,
        span: Span,
    ) -> NodeId {
        let w = self.width(a);
        debug_assert_eq!(w, self.width(b));
        let o = op(a, b);
        if let Some((x, y)) = self.consts2(a, b) {
            let folded = match &o {
                Op::Add(..) => Some(x.add(&y)),
                Op::Sub(..) => Some(x.sub(&y)),
                Op::Mul(..) => Some(x.mul(&y)),
                // Division by zero is undefined: never folded.
                Op::DivU(..) if !y.is_zero() => Some(x.udiv(&y)),
                Op::DivS(..) if !y.is_zero() => Some(x.sdiv(&y)),
                Op::ModU(..) if !y.is_zero() => Some(x.urem(&y)),
                Op::ModS(..) if !y.is_zero() => Some(x.srem(&y)),
                Op::Shl(..) => Some(shift(&x, &y, 0)),
                Op::ShrU(..) => Some(shift(&x, &y, 1)),
                Op::ShrS(..) => Some(shift(&x, &y, 2)),
                _ => None,
            };
            if let Some(v) = folded {
                return self.konst(v, span);
            }
        }
        self.push(o, w, span)
    }

    pub fn add(&mut self, a: NodeId, b: NodeId, span: Span) -> NodeId {
        self.binary(Op::Add, a, b, span)
    }
    pub fn sub(&mut self, a: NodeId, b: NodeId, span: Span) -> NodeId {
        self.binary(Op::Sub, a, b, span)
    }

    /// `and`, `or`, `xor` over one or more same-width operands.
    pub fn bitwise(&mut self, kind: u8, ops: Vec<NodeId>, span: Span) -> NodeId {
        let w = self.width(ops[0]);
        if ops.len() == 1 {
            return ops[0];
        }
        if ops.iter().all(|o| self.as_const(*o).is_some()) {
            let mut acc = self.as_const(ops[0]).cloned().expect("const");
            for o in &ops[1..] {
                let c = self.as_const(*o).cloned().expect("const");
                acc = match kind {
                    0 => acc.and(&c),
                    1 => acc.or(&c),
                    _ => acc.xor(&c),
                };
            }
            return self.konst(acc, span);
        }
        let op = match kind {
            0 => Op::And(ops),
            1 => Op::Or(ops),
            _ => Op::Xor(ops),
        };
        self.push(op, w, span)
    }

    pub fn and2(&mut self, a: NodeId, b: NodeId, span: Span) -> NodeId {
        // Fold the common `true && x` of path conditions.
        if let Some(c) = self.as_const(a) {
            if bits_of(c).iter().all(|b| *b) {
                return b;
            }
            if c.is_zero() {
                return a;
            }
        }
        if let Some(c) = self.as_const(b) {
            if bits_of(c).iter().all(|b| *b) {
                return a;
            }
            if c.is_zero() {
                return b;
            }
        }
        self.bitwise(0, vec![a, b], span)
    }

    pub fn or2(&mut self, a: NodeId, b: NodeId, span: Span) -> NodeId {
        if let Some(c) = self.as_const(a)
            && c.is_zero()
        {
            return b;
        }
        if let Some(c) = self.as_const(b)
            && c.is_zero()
        {
            return a;
        }
        self.bitwise(1, vec![a, b], span)
    }

    pub fn not(&mut self, a: NodeId, span: Span) -> NodeId {
        let w = self.width(a);
        if let Some(c) = self.as_const(a) {
            let v = from_bits(&bits_of(c).iter().map(|b| !b).collect::<Vec<_>>());
            return self.konst(v, span);
        }
        self.push(Op::Not(a), w, span)
    }

    pub fn neg(&mut self, a: NodeId, span: Span) -> NodeId {
        let w = self.width(a);
        if let Some(c) = self.as_const(a) {
            let v = APInt::zero(nz(w)).sub(c);
            return self.konst(v, span);
        }
        self.push(Op::Neg(a), w, span)
    }

    pub fn icmp(&mut self, p: Pred, a: NodeId, b: NodeId, span: Span) -> NodeId {
        if let Some((x, y)) = self.consts2(a, b) {
            let r = match p {
                Pred::Eq => x == y,
                Pred::Ne => x != y,
                Pred::Ult => x.ult(&y),
                Pred::Ule => x.ule(&y),
                Pred::Ugt => x.ugt(&y),
                Pred::Uge => x.uge(&y),
                Pred::Slt => x.slt(&y),
                Pred::Sle => x.sle(&y),
                Pred::Sgt => x.sgt(&y),
                Pred::Sge => x.sge(&y),
            };
            return self.u64(r as u64, 1, span);
        }
        self.push(Op::Icmp(p, a, b), 1, span)
    }

    pub fn mux(&mut self, c: NodeId, t: NodeId, f: NodeId, span: Span) -> NodeId {
        if t == f {
            return t;
        }
        if let Some(cv) = self.as_const(c) {
            return if cv.is_zero() { f } else { t };
        }
        let w = self.width(t);
        self.push(Op::Mux(c, t, f), w, span)
    }

    /// Concatenate, most significant first.
    pub fn concat(&mut self, parts: Vec<NodeId>, span: Span) -> NodeId {
        if parts.len() == 1 {
            return parts[0];
        }
        let w = parts.iter().map(|p| self.width(*p)).sum();
        if parts.iter().all(|p| self.as_const(*p).is_some()) {
            let mut bits = Vec::new();
            for p in parts.iter().rev() {
                bits.extend(bits_of(self.as_const(*p).expect("const")));
            }
            return self.konst(from_bits(&bits), span);
        }
        self.push(Op::Concat(parts), w, span)
    }

    pub fn extract(&mut self, a: NodeId, lo: u32, w: u32, span: Span) -> NodeId {
        if lo == 0 && w == self.width(a) {
            return a;
        }
        if let Some(c) = self.as_const(a) {
            let bits = bits_of(c);
            return self.konst(from_bits(&bits[lo as usize..(lo + w) as usize]), span);
        }
        self.push(Op::Extract(a, lo), w, span)
    }

    pub fn replicate(&mut self, a: NodeId, n: u32, span: Span) -> NodeId {
        if n == 1 {
            return a;
        }
        let w = self.width(a) * n;
        if let Some(c) = self.as_const(a) {
            let b = bits_of(c);
            let mut bits = Vec::new();
            for _ in 0..n {
                bits.extend(b.iter().copied());
            }
            return self.konst(from_bits(&bits), span);
        }
        self.push(Op::Replicate(a, n), w, span)
    }

    pub fn reduce(&mut self, kind: u8, a: NodeId, span: Span) -> NodeId {
        if let Some(c) = self.as_const(a) {
            let b = bits_of(c);
            let r = match kind {
                0 => b.iter().all(|x| *x),
                1 => b.iter().any(|x| *x),
                _ => b.iter().filter(|x| **x).count() % 2 == 1,
            };
            return self.u64(r as u64, 1, span);
        }
        if self.width(a) == 1 && kind != 2 {
            return a;
        }
        let op = match kind {
            0 => Op::RedAnd(a),
            1 => Op::RedOr(a),
            _ => Op::Parity(a),
        };
        self.push(op, 1, span)
    }

    /// Resize to `w` bits: truncate, or extend with zeros or sign copies.
    pub fn resize(&mut self, a: NodeId, w: u32, signed: bool, span: Span) -> NodeId {
        let aw = self.width(a);
        if aw == w {
            return a;
        }
        if aw > w {
            return self.extract(a, 0, w, span);
        }
        let ext = w - aw;
        let hi = if signed {
            let sign = self.extract(a, aw - 1, 1, span);
            self.replicate(sign, ext, span)
        } else {
            self.zero(ext, span)
        };
        self.concat(vec![hi, a], span)
    }

    /// Reduce to one bit: `a != 0`.
    pub fn to_bool(&mut self, a: NodeId, span: Span) -> NodeId {
        self.reduce(1, a, span)
    }

    /// A shift amount for a value of width `w`: same width, saturated so that
    /// an amount that does not fit still shifts everything out.
    pub fn shift_amount(&mut self, amt: NodeId, w: u32, span: Span) -> NodeId {
        let aw = self.width(amt);
        if aw <= w {
            return self.resize(amt, w, false, span);
        }
        // amt >= w ? (all ones, which is >= w) : amt[w-1:0]
        let limit = self.u64(w as u64, aw, span);
        let big = self.icmp(Pred::Uge, amt, limit, span);
        let low = self.extract(amt, 0, w, span);
        let all = self.ones(w, span);
        self.mux(big, all, low, span)
    }
}

/// How a signal is used: decides its IR type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigKind {
    Data,
    /// `!seq.clock`
    Clock,
    /// `!seq.reset`
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegReset {
    pub reset: VarId,
    pub is_async: bool,
    pub active_low: bool,
    /// A constant node.
    pub value: NodeId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reg {
    pub clock: VarId,
    pub next: NodeId,
    pub reset: Option<RegReset>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Driver {
    None,
    /// A module input port.
    Input,
    Comb(NodeId),
    Reg(Reg),
    /// An output of instance `inst`, port `port`. Resolved by flattening.
    InstOut {
        inst: usize,
        port: String,
    },
}

#[derive(Debug, Clone)]
pub struct Var {
    /// Name within the specialization, for example `count`, `regs[3]` or
    /// `g_reg[2].tmp`. Flattening prefixes the instance path.
    pub name: String,
    pub width: u32,
    pub signed: bool,
    pub driver: Driver,
    /// Where the driver is, for FE301.
    pub driver_span: Span,
    pub span: Span,
    pub kind: SigKind,
    /// The first read as data, if any (FE302, FE402, FE408).
    pub data_read: Option<Span>,
    /// Used as a clock (`posedge v`) or as a reset.
    pub clock_use: Option<Span>,
    pub reset_use: Option<Span>,
    /// A process-local temporary: never materialized.
    pub local: bool,
}

#[derive(Debug, Clone)]
pub struct MemWrite {
    pub clock: VarId,
    pub addr: NodeId,
    pub data: NodeId,
    pub enable: NodeId,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Mem {
    pub name: String,
    pub depth: u64,
    pub width: u32,
    pub addr_width: u32,
    pub writes: Vec<MemWrite>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct MemPort {
    pub mem: MemId,
    pub clock: VarId,
    pub addr: NodeId,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct InstConn {
    pub port: String,
    pub node: NodeId,
    /// Set when the connection is a bare signal name, which can carry a clock
    /// or a reset.
    pub bare: Option<VarId>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Inst {
    pub name: String,
    pub module: String,
    /// Index of the child specialization in the design.
    pub spec: usize,
    pub inputs: Vec<InstConn>,
    /// Child output port → parent variable driven by it.
    pub outputs: Vec<(String, VarId)>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    In,
    Out,
}

#[derive(Debug, Clone)]
pub struct Port {
    pub name: String,
    pub dir: Dir,
    pub var: VarId,
    pub span: Span,
}

/// One elaborated module specialization.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub module: String,
    /// The parameter values that identify this specialization.
    pub key: String,
    pub span: Span,
    pub ports: Vec<Port>,
    pub graph: Graph,
    pub vars: Vec<Var>,
    pub mems: Vec<Mem>,
    pub mem_ports: Vec<MemPort>,
    pub insts: Vec<Inst>,
}

impl Spec {
    pub fn var(&self, v: VarId) -> &Var {
        &self.vars[v.0 as usize]
    }
    pub fn var_mut(&mut self, v: VarId) -> &mut Var {
        &mut self.vars[v.0 as usize]
    }
    pub fn port(&self, name: &str) -> Option<&Port> {
        self.ports.iter().find(|p| p.name == name)
    }
}
