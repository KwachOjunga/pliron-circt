//! A cycle simulator for the flat elaborated design.
//!
//! It executes the transition system the import defines
//! (`docs/frontend_subset.md`, "Semantic model"): one rising clock edge per
//! [`Sim::step`]. It exists to check the import against Verilator traces of
//! the reference corpus. Gate G1 (issue 007) will run the same comparison on
//! the emitted IR.
//!
//! Undefined state (unreset registers and memories before their first write)
//! starts at 0, which is what Verilator does by default.

use crate::graph::*;
use pliron::utils::apint::APInt;
use std::collections::HashMap;

pub struct Sim<'s> {
    spec: &'s Spec,
    /// Current value of every register variable.
    state: HashMap<VarId, APInt>,
    /// Memory contents.
    mems: Vec<Vec<APInt>>,
    /// Data output of each read port.
    ports: Vec<APInt>,
    inputs: HashMap<VarId, APInt>,
    by_name: HashMap<String, VarId>,
}

impl<'s> Sim<'s> {
    pub fn new(spec: &'s Spec) -> Self {
        let mut state = HashMap::new();
        for (i, v) in spec.vars.iter().enumerate() {
            if matches!(v.driver, Driver::Reg(_)) {
                state.insert(VarId(i as u32), APInt::zero(nz(v.width)));
            }
        }
        let mems = spec
            .mems
            .iter()
            .map(|m| vec![APInt::zero(nz(m.width)); m.depth as usize])
            .collect();
        let ports = spec
            .mem_ports
            .iter()
            .map(|p| APInt::zero(nz(spec.mems[p.mem.0 as usize].width)))
            .collect();
        let by_name = spec.ports.iter().map(|p| (p.name.clone(), p.var)).collect();
        Sim {
            spec,
            state,
            mems,
            ports,
            inputs: HashMap::new(),
            by_name,
        }
    }

    /// Set an input port. Clock ports are ignored: [`Sim::step`] is the edge.
    pub fn set(&mut self, port: &str, value: u64) {
        if let Some(v) = self.by_name.get(port).copied() {
            let w = self.spec.var(v).width;
            self.inputs.insert(v, konst_u64(value, w));
        }
    }

    pub fn has_port(&self, port: &str) -> bool {
        self.by_name.contains_key(port)
    }

    /// The current value of a port.
    pub fn get(&self, port: &str) -> Option<APInt> {
        let v = *self.by_name.get(port)?;
        let mut ev = Eval::new(self);
        Some(ev.var(v))
    }

    /// The current value of any variable, by its flat name.
    pub fn get_var(&self, name: &str) -> Option<APInt> {
        let i = self.spec.vars.iter().position(|v| v.name == name)?;
        let mut ev = Eval::new(self);
        Some(ev.var(VarId(i as u32)))
    }

    /// One rising edge of the clock.
    pub fn step(&mut self) {
        let mut ev = Eval::new(self);
        let mut next_state = Vec::new();
        for (i, v) in self.spec.vars.iter().enumerate() {
            if let Driver::Reg(r) = &v.driver {
                let mut value = ev.node(r.next);
                if let Some(rr) = &r.reset {
                    let rv = ev.var(rr.reset);
                    let asserted = rv.is_zero() == rr.active_low;
                    if asserted {
                        value = ev.node(rr.value);
                    }
                }
                next_state.push((VarId(i as u32), value));
            }
        }
        let mut writes = Vec::new();
        for (m, mem) in self.spec.mems.iter().enumerate() {
            for w in &mem.writes {
                if !ev.node(w.enable).is_zero() {
                    let a = to_u64_checked(&ev.node(w.addr)).unwrap_or(u64::MAX);
                    writes.push((m, a, ev.node(w.data)));
                }
            }
        }
        let mut reads = Vec::new();
        for (p, port) in self.spec.mem_ports.iter().enumerate() {
            let a = to_u64_checked(&ev.node(port.addr)).unwrap_or(u64::MAX) as usize;
            let mem = &self.mems[port.mem.0 as usize];
            let w = self.spec.mems[port.mem.0 as usize].width;
            reads.push((p, mem.get(a).cloned().unwrap_or_else(|| APInt::zero(nz(w)))));
        }
        drop(ev);
        for (v, value) in next_state {
            self.state.insert(v, value);
        }
        for (m, a, d) in writes {
            if let Some(slot) = self.mems[m].get_mut(a as usize) {
                *slot = d;
            }
        }
        for (p, d) in reads {
            self.ports[p] = d;
        }
    }
}

/// Evaluation of the combinational graph for the current state and inputs.
struct Eval<'a, 's> {
    sim: &'a Sim<'s>,
    nodes: Vec<Option<APInt>>,
    vars: Vec<Option<APInt>>,
}

impl<'a, 's> Eval<'a, 's> {
    fn new(sim: &'a Sim<'s>) -> Self {
        Eval {
            sim,
            nodes: vec![None; sim.spec.graph.nodes.len()],
            vars: vec![None; sim.spec.vars.len()],
        }
    }

    fn var(&mut self, v: VarId) -> APInt {
        if let Some(x) = &self.vars[v.0 as usize] {
            return x.clone();
        }
        let var = self.sim.spec.var(v);
        let value = match &var.driver {
            Driver::Input => self
                .sim
                .inputs
                .get(&v)
                .cloned()
                .unwrap_or_else(|| APInt::zero(nz(var.width))),
            Driver::Reg(_) => self.sim.state[&v].clone(),
            Driver::Comb(n) => self.node(*n),
            _ => APInt::zero(nz(var.width)),
        };
        self.vars[v.0 as usize] = Some(value.clone());
        value
    }

    /// Evaluate a node, with an explicit stack (cones can be deep).
    fn node(&mut self, root: NodeId) -> APInt {
        let mut stack = vec![(root, false)];
        while let Some((n, ready)) = stack.pop() {
            if self.nodes[n.0 as usize].is_some() {
                continue;
            }
            let node = &self.sim.spec.graph.nodes[n.0 as usize];
            let deps = operands(&node.op);
            if !ready {
                stack.push((n, true));
                for d in deps {
                    if self.nodes[d.0 as usize].is_none() {
                        stack.push((d, false));
                    }
                }
                if let Op::Var(v) = &node.op
                    && self.vars[v.0 as usize].is_none()
                    && let Driver::Comb(dn) = &self.sim.spec.var(*v).driver
                    && self.nodes[dn.0 as usize].is_none()
                {
                    stack.push((*dn, false));
                }
                continue;
            }
            let v = self.compute(node);
            self.nodes[n.0 as usize] = Some(v);
        }
        self.nodes[root.0 as usize].clone().expect("evaluated")
    }

    fn get(&self, n: NodeId) -> &APInt {
        self.nodes[n.0 as usize]
            .as_ref()
            .expect("operand evaluated")
    }

    fn compute(&mut self, node: &Node) -> APInt {
        let w = node.width;
        match &node.op {
            Op::Const { value, .. } => value.clone(),
            Op::Var(v) => self.var(*v),
            Op::MemRead(p) => self.sim.ports[p.0 as usize].clone(),
            Op::Add(a, b) => self.get(*a).add(self.get(*b)),
            Op::Sub(a, b) => self.get(*a).sub(self.get(*b)),
            Op::Mul(a, b) => self.get(*a).mul(self.get(*b)),
            Op::DivU(a, b) | Op::DivS(a, b) | Op::ModU(a, b) | Op::ModS(a, b) => {
                let (x, y) = (self.get(*a), self.get(*b));
                if y.is_zero() {
                    // Undefined; the synth lowering refines it to all ones.
                    from_bits(&vec![true; w as usize])
                } else {
                    match &node.op {
                        Op::DivU(..) => x.udiv(y),
                        Op::DivS(..) => x.sdiv(y),
                        Op::ModU(..) => x.urem(y),
                        _ => x.srem(y),
                    }
                }
            }
            Op::And(v) | Op::Or(v) | Op::Xor(v) => {
                let mut acc = self.get(v[0]).clone();
                for n in &v[1..] {
                    let y = self.get(*n);
                    acc = match &node.op {
                        Op::And(_) => acc.and(y),
                        Op::Or(_) => acc.or(y),
                        _ => acc.xor(y),
                    };
                }
                acc
            }
            Op::Not(a) => from_bits(&bits_of(self.get(*a)).iter().map(|b| !b).collect::<Vec<_>>()),
            Op::Neg(a) => APInt::zero(nz(w)).sub(self.get(*a)),
            Op::Shl(a, b) | Op::ShrU(a, b) | Op::ShrS(a, b) => {
                let mut g = Graph::default();
                let x = g.konst(self.get(*a).clone(), node.span);
                let y = g.konst(self.get(*b).clone(), node.span);
                let r = match &node.op {
                    Op::Shl(..) => g.binary(Op::Shl, x, y, node.span),
                    Op::ShrU(..) => g.binary(Op::ShrU, x, y, node.span),
                    _ => g.binary(Op::ShrS, x, y, node.span),
                };
                g.as_const(r).expect("folded").clone()
            }
            Op::Icmp(p, a, b) => {
                let mut g = Graph::default();
                let x = g.konst(self.get(*a).clone(), node.span);
                let y = g.konst(self.get(*b).clone(), node.span);
                let r = g.icmp(*p, x, y, node.span);
                g.as_const(r).expect("folded").clone()
            }
            Op::Mux(c, a, b) => {
                if self.get(*c).is_zero() {
                    self.get(*b).clone()
                } else {
                    self.get(*a).clone()
                }
            }
            Op::Concat(v) => {
                let mut bits = Vec::new();
                for n in v.iter().rev() {
                    bits.extend(bits_of(self.get(*n)));
                }
                from_bits(&bits)
            }
            Op::Extract(a, lo) => {
                let b = bits_of(self.get(*a));
                from_bits(&b[*lo as usize..(*lo + w) as usize])
            }
            Op::Replicate(a, n) => {
                let b = bits_of(self.get(*a));
                let mut bits = Vec::new();
                for _ in 0..*n {
                    bits.extend(b.iter().copied());
                }
                from_bits(&bits)
            }
            Op::RedAnd(a) => konst_u64(bits_of(self.get(*a)).iter().all(|b| *b) as u64, 1),
            Op::RedOr(a) => konst_u64(!self.get(*a).is_zero() as u64, 1),
            Op::Parity(a) => konst_u64(
                (bits_of(self.get(*a)).iter().filter(|b| **b).count() % 2) as u64,
                1,
            ),
        }
    }
}

/// Operand nodes of an op.
pub fn operands(op: &Op) -> Vec<NodeId> {
    match op {
        Op::Const { .. } | Op::Var(_) | Op::MemRead(_) => Vec::new(),
        Op::And(v) | Op::Or(v) | Op::Xor(v) | Op::Concat(v) => v.clone(),
        Op::Not(a)
        | Op::Neg(a)
        | Op::Extract(a, _)
        | Op::Replicate(a, _)
        | Op::RedAnd(a)
        | Op::RedOr(a)
        | Op::Parity(a) => vec![*a],
        Op::Add(a, b)
        | Op::Sub(a, b)
        | Op::Mul(a, b)
        | Op::DivU(a, b)
        | Op::DivS(a, b)
        | Op::ModU(a, b)
        | Op::ModS(a, b)
        | Op::Shl(a, b)
        | Op::ShrU(a, b)
        | Op::ShrS(a, b)
        | Op::Icmp(_, a, b) => vec![*a, *b],
        Op::Mux(c, a, b) => vec![*c, *a, *b],
    }
}
