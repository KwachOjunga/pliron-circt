//! Pass 7: emit the flat design into one pliron `Context`.
//!
//! This is the only pass that touches `Context`, and it makes no decisions:
//! every width, signedness, mux, register and reset policy was fixed by
//! elaboration. Each node becomes one `comb` / `hw` op, each variable one named
//! `hw.wire`, each register a `seq.compreg` or `seq.firreg`, and each memory a
//! `seq.hlmem` with its read and write ports.
//!
//! The module body is a graph region, so a variable's wire is created first
//! with a placeholder input and connected to its driver afterwards. That is
//! how register feedback (and anything read before it is defined) is built.

use crate::graph::*;
use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::{BoolAttr, IntegerAttr},
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    identifier::Identifier,
    op::Op as _,
    operation::Operation,
    r#type::TypeHandle,
    value::Value,
};
use pliron_circt::{
    comb::{
        AddOp, AllOp, AndOp, AnyOp, ConcatOp, DivSOp, DivUOp, ExtractOp, ICmpOp, ICmpPredicate,
        ModSOp, ModUOp, MulOp, MuxOp, NegOp, NotOp, OrOp, ParityOp, ReplicateOp, ShlOp, ShrSOp,
        ShrUOp, SubOp, XorOp,
    },
    hw::{ConstantOp, ModuleOp, ModuleType, OutputOp, WireOp},
    register_all,
    seq::{
        ClockType, CompRegOp, FirRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType, ResetType,
    },
};
use std::collections::HashMap;

pub struct Pass7Output {
    pub module: Option<ModuleOp>,
    /// Problems the emitter found (an importer bug if they ever occur).
    pub errors: Vec<String>,
}

fn int_ty(ctx: &mut Context, w: u32) -> TypeHandle {
    IntegerType::get(ctx, w, Signedness::Signless).into()
}

fn u64_attr(ctx: &mut Context, v: u64) -> IntegerAttr {
    let ty = IntegerType::get(ctx, 64, Signedness::Signless);
    IntegerAttr::new(ty, konst_u64(v, 64))
}

fn var_type(ctx: &mut Context, v: &Var) -> TypeHandle {
    match v.kind {
        SigKind::Clock => ClockType::get(ctx).into(),
        SigKind::Reset => ResetType::get(ctx).into(),
        SigKind::Data => int_ty(ctx, v.width),
    }
}

struct Emitter<'s> {
    spec: &'s Spec,
    body: Ptr<BasicBlock>,
    nodes: Vec<Option<Value>>,
    /// Value of each variable: a block argument or a wire's result.
    vars: Vec<Option<Value>>,
    /// The wire op of each variable that has one.
    wires: HashMap<VarId, Ptr<Operation>>,
    mems: Vec<Value>,
    ports: Vec<Option<Value>>,
    placeholders: HashMap<u32, Value>,
}

impl<'s> Emitter<'s> {
    fn append(&self, ctx: &Context, op: Ptr<Operation>) {
        op.insert_at_back(self.body, ctx);
    }

    fn placeholder(&mut self, ctx: &mut Context, w: u32) -> Value {
        if let Some(v) = self.placeholders.get(&w) {
            return *v;
        }
        let ty = IntegerType::get(ctx, w, Signedness::Signless);
        let c = ConstantOp::new(ctx, IntegerAttr::new(ty, APIntZero::zero(w)));
        self.append(ctx, c.get_operation());
        let v = c.result(ctx);
        self.placeholders.insert(w, v);
        v
    }

    fn node(&self, n: NodeId) -> Value {
        self.nodes[n.0 as usize].expect("node emitted in order")
    }

    fn emit_node(&mut self, ctx: &mut Context, id: usize) -> Result<Value, String> {
        let node = &self.spec.graph.nodes[id];
        let w = node.width;
        let ty = int_ty(ctx, w);
        let i1 = int_ty(ctx, 1);
        let n = |e: &Self, x: &NodeId| e.node(*x);
        let op: Ptr<Operation> = match &node.op {
            Op::Const { value, x_assumed } => {
                let ity = IntegerType::get(ctx, w, Signedness::Signless);
                let c = ConstantOp::new(ctx, IntegerAttr::new(ity, value.clone()));
                if *x_assumed {
                    // Debug attribute: the value was chosen for a source `x`
                    // (docs/frontend_subset.md, "4-state policy").
                    let key: Identifier = "x_assumed".try_into().expect("identifier");
                    c.get_operation()
                        .deref_mut(ctx)
                        .attributes
                        .set(key, BoolAttr::new(true));
                }
                c.get_operation()
            }
            Op::Var(v) => {
                return self.vars[v.0 as usize]
                    .ok_or_else(|| format!("variable '{}' has no value", self.spec.var(*v).name));
            }
            Op::MemRead(p) => {
                if let Some(v) = self.ports[p.0 as usize] {
                    return Ok(v);
                }
                let port = &self.spec.mem_ports[p.0 as usize];
                let clock = self.vars[port.clock.0 as usize].ok_or("clock has no value")?;
                let mem = self.mems[port.mem.0 as usize];
                let addr = self.node(port.addr);
                let r = HLMemReadOp::new(ctx, clock, mem, addr, ty);
                self.append(ctx, r.get_operation());
                let v = r.get_operation().deref(ctx).get_result(0);
                self.ports[p.0 as usize] = Some(v);
                return Ok(v);
            }
            Op::Add(a, b) => AddOp::new(ctx, vec![n(self, a), n(self, b)], ty).get_operation(),
            Op::Sub(a, b) => SubOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::Mul(a, b) => MulOp::new(ctx, vec![n(self, a), n(self, b)], ty).get_operation(),
            Op::DivU(a, b) => DivUOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::DivS(a, b) => DivSOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::ModU(a, b) => ModUOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::ModS(a, b) => ModSOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::And(v) => {
                AndOp::new(ctx, v.iter().map(|x| self.node(*x)).collect(), ty).get_operation()
            }
            Op::Or(v) => {
                OrOp::new(ctx, v.iter().map(|x| self.node(*x)).collect(), ty).get_operation()
            }
            Op::Xor(v) => {
                XorOp::new(ctx, v.iter().map(|x| self.node(*x)).collect(), ty).get_operation()
            }
            Op::Not(a) => NotOp::new(ctx, n(self, a), ty).get_operation(),
            Op::Neg(a) => NegOp::new(ctx, n(self, a), ty).get_operation(),
            Op::Shl(a, b) => ShlOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::ShrU(a, b) => ShrUOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::ShrS(a, b) => ShrSOp::new(ctx, n(self, a), n(self, b), ty).get_operation(),
            Op::Icmp(p, a, b) => {
                let pred = match p {
                    Pred::Eq => ICmpPredicate::EQ,
                    Pred::Ne => ICmpPredicate::NE,
                    Pred::Ult => ICmpPredicate::ULT,
                    Pred::Ule => ICmpPredicate::ULE,
                    Pred::Ugt => ICmpPredicate::UGT,
                    Pred::Uge => ICmpPredicate::UGE,
                    Pred::Slt => ICmpPredicate::SLT,
                    Pred::Sle => ICmpPredicate::SLE,
                    Pred::Sgt => ICmpPredicate::SGT,
                    Pred::Sge => ICmpPredicate::SGE,
                };
                ICmpOp::new(ctx, pred, n(self, a), n(self, b), i1).get_operation()
            }
            Op::Mux(c, a, b) => {
                MuxOp::new(ctx, n(self, c), n(self, a), n(self, b), ty).get_operation()
            }
            Op::Concat(v) => {
                ConcatOp::new(ctx, v.iter().map(|x| self.node(*x)).collect(), ty).get_operation()
            }
            Op::Extract(a, lo) => {
                let attr = u64_attr(ctx, *lo as u64);
                ExtractOp::new(ctx, n(self, a), attr, ty).get_operation()
            }
            Op::Replicate(a, k) => {
                let attr = u64_attr(ctx, *k as u64);
                ReplicateOp::new(ctx, n(self, a), attr, ty).get_operation()
            }
            Op::RedAnd(a) => AllOp::new(ctx, n(self, a), i1).get_operation(),
            Op::RedOr(a) => AnyOp::new(ctx, n(self, a), i1).get_operation(),
            Op::Parity(a) => ParityOp::new(ctx, n(self, a), i1).get_operation(),
        };
        self.append(ctx, op);
        Ok(op.deref(ctx).get_result(0))
    }
}

/// Nodes reachable from a driver, a memory port or a memory write.
fn live_nodes(flat: &Spec) -> Vec<bool> {
    let mut live = vec![false; flat.graph.nodes.len()];
    let mut stack: Vec<NodeId> = Vec::new();
    for v in &flat.vars {
        match &v.driver {
            Driver::Comb(n) => stack.push(*n),
            Driver::Reg(r) => {
                stack.push(r.next);
                if let Some(rr) = &r.reset {
                    stack.push(rr.value);
                }
            }
            _ => {}
        }
    }
    for p in &flat.mem_ports {
        stack.push(p.addr);
    }
    for m in &flat.mems {
        for w in &m.writes {
            stack.extend([w.addr, w.data, w.enable]);
        }
    }
    while let Some(n) = stack.pop() {
        if live[n.0 as usize] {
            continue;
        }
        live[n.0 as usize] = true;
        stack.extend(crate::sim::operands(&flat.graph.node(n).op));
    }
    live
}

/// Helper to build zero constants of any width.
struct APIntZero;
impl APIntZero {
    fn zero(w: u32) -> pliron::utils::apint::APInt {
        pliron::utils::apint::APInt::zero(nz(w))
    }
}

/// Emit the flat design as one `hw.module`.
pub fn run_pass7(ctx: &mut Context, flat: &Spec) -> Pass7Output {
    register_all(ctx);
    let mut errors = Vec::new();

    // Signature.
    let mut inputs: Vec<(String, TypeHandle)> = Vec::new();
    let mut outputs: Vec<(String, TypeHandle)> = Vec::new();
    for p in &flat.ports {
        let v = flat.var(p.var);
        let ty = var_type(ctx, v);
        match p.dir {
            Dir::In => inputs.push((p.name.clone(), ty)),
            Dir::Out => outputs.push((p.name.clone(), int_ty(ctx, v.width))),
        }
    }
    let ins: Vec<(&str, TypeHandle)> = inputs.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let outs: Vec<(&str, TypeHandle)> = outputs.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let signature = match ModuleType::from_ports(ctx, &ins, &outs) {
        Ok(s) => s,
        Err(e) => {
            errors.push(format!("module signature: {e}"));
            return Pass7Output {
                module: None,
                errors,
            };
        }
    };
    let ident: Identifier = match flat.module.as_str().try_into() {
        Ok(i) => i,
        Err(_) => {
            errors.push(format!(
                "module name '{}' is not a valid identifier",
                flat.module
            ));
            return Pass7Output {
                module: None,
                errors,
            };
        }
    };
    let module = ModuleOp::new(ctx, ident, signature);
    let body = module.get_body(ctx);

    let mut e = Emitter {
        spec: flat,
        body,
        nodes: vec![None; flat.graph.nodes.len()],
        vars: vec![None; flat.vars.len()],
        wires: HashMap::new(),
        mems: Vec::new(),
        ports: vec![None; flat.mem_ports.len()],
        placeholders: HashMap::new(),
    };

    // Inputs are block arguments.
    let mut in_idx = 0;
    for p in &flat.ports {
        if p.dir == Dir::In {
            let arg = module.get_input(ctx, in_idx);
            if let Ok(id) = Identifier::try_from(p.name.as_str()) {
                arg.set_name(ctx, Some(id));
            }
            e.vars[p.var.0 as usize] = Some(arg);
            in_idx += 1;
        }
    }
    // A named wire for every other driven variable.
    for (i, v) in flat.vars.iter().enumerate() {
        if e.vars[i].is_some() || v.local || v.driver == Driver::None || v.driver == Driver::Input {
            continue;
        }
        if v.kind != SigKind::Data {
            errors.push(format!("internal clock or reset '{}' has a driver", v.name));
            continue;
        }
        let ph = e.placeholder(ctx, v.width);
        let w = WireOp::new(ctx, v.name.clone().into(), ph);
        e.append(ctx, w.get_operation());
        e.vars[i] = Some(w.result(ctx));
        e.wires.insert(VarId(i as u32), w.get_operation());
    }
    // Memories.
    for m in &flat.mems {
        let elem = int_ty(ctx, m.width);
        let mty: TypeHandle = MemoryType::get(ctx, m.depth, elem).into();
        // Nonblocking writes commit after every read: read-first
        // (docs/frontend_subset.md, "Memories and arrays").
        let op = HLMemOp::new(ctx, mty, "read-first");
        e.append(ctx, op.get_operation());
        e.mems.push(op.get_operation().deref(ctx).get_result(0));
    }
    // Live nodes, in creation order (operands always come first). Folding
    // leaves dead constants behind; they are not emitted.
    let live = live_nodes(flat);
    for i in 0..flat.graph.nodes.len() {
        if !live[i] {
            continue;
        }
        match e.emit_node(ctx, i) {
            Ok(v) => e.nodes[i] = Some(v),
            Err(msg) => {
                errors.push(msg);
                return Pass7Output {
                    module: None,
                    errors,
                };
            }
        }
    }
    // Drivers.
    for (i, v) in flat.vars.iter().enumerate() {
        let Some(wire) = e.wires.get(&VarId(i as u32)).copied() else {
            continue;
        };
        let value = match &v.driver {
            Driver::Comb(n) => e.node(*n),
            Driver::Reg(r) => {
                let ty = int_ty(ctx, v.width);
                let Some(clock) = e.vars[r.clock.0 as usize] else {
                    errors.push(format!("register '{}' has no clock value", v.name));
                    continue;
                };
                let next = e.node(r.next);
                let op = match &r.reset {
                    None => CompRegOp::new(ctx, clock, next, ty).get_operation(),
                    Some(rr) => {
                        let Some(reset) = e.vars[rr.reset.0 as usize] else {
                            errors.push(format!("register '{}' has no reset value", v.name));
                            continue;
                        };
                        let rv = e.node(rr.value);
                        let pol = if rr.active_low {
                            "active_low"
                        } else {
                            "active_high"
                        };
                        FirRegOp::new(ctx, clock, next, reset, rv, ty, rr.is_async, pol)
                            .get_operation()
                    }
                };
                e.append(ctx, op);
                op.deref(ctx).get_result(0)
            }
            _ => continue,
        };
        Operation::replace_operand(wire, ctx, 0, value);
    }
    // Memory writes.
    for (m, mem) in flat.mems.iter().enumerate() {
        for w in &mem.writes {
            let Some(clock) = e.vars[w.clock.0 as usize] else {
                continue;
            };
            let op = HLMemWriteOp::new(
                ctx,
                clock,
                e.mems[m],
                e.node(w.addr),
                e.node(w.data),
                e.node(w.enable),
            );
            e.append(ctx, op.get_operation());
        }
    }
    // Outputs.
    let mut outs = Vec::new();
    for p in &flat.ports {
        if p.dir == Dir::Out {
            match e.vars[p.var.0 as usize] {
                Some(v) => outs.push(v),
                None => {
                    errors.push(format!("output '{}' has no value", p.name));
                    return Pass7Output {
                        module: None,
                        errors,
                    };
                }
            }
        }
    }
    let out = OutputOp::new(ctx, outs);
    e.append(ctx, out.get_operation());
    // Drop placeholders that nothing uses any more.
    for v in e.placeholders.values() {
        if v.num_uses(ctx) == 0
            && let Some(op) = v.defining_op()
        {
            Operation::erase(op, ctx);
        }
    }
    Pass7Output {
        module: Some(module),
        errors,
    }
}
