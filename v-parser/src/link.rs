//! Design-level checks and flattening (the serial half of pass 6).
//!
//! Elaboration sees one module at a time, so some facts are only known once
//! every specialization exists:
//!
//! - which ports carry a clock or a reset: a port is a clock if the module
//!   uses it as `posedge`, or connects it to a child's clock port;
//! - whether a clock or reset is also used as data (FE402, FE408);
//! - whether something read is ever driven (FE302);
//! - how many clocks the design has (FE404) and whether the design config
//!   agrees (FE405, FE409, FE411);
//! - combinational loops across modules (FE303).
//!
//! [`flatten`] then inlines the hierarchy into one [`Spec`] (v1 flattens; see
//! `docs/frontend_subset.md`, "Hierarchy").

use crate::graph::*;
use crate::plan::{Diagnostic, SourceSpan as Span};
use std::collections::HashMap;

/// What the design config (or the command line) claims.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesignConfig {
    pub top: Option<String>,
    pub clock: Option<String>,
    /// From `clock_period_ns`. The import does not use it; the timing constraints do.
    pub clock_period_ps: Option<u64>,
    pub reset: Option<String>,
    /// `Some(true)` for `async`, `Some(false)` for `sync`.
    pub reset_async: Option<bool>,
    /// `Some(true)` for `active_low`.
    pub reset_active_low: Option<bool>,
}

/// Every specialization, and which one is the top.
#[derive(Debug, Clone, Default)]
pub struct Design {
    pub specs: Vec<Spec>,
    pub top: usize,
}

/// Children before parents, from the top.
pub fn bottom_up(design: &Design) -> Vec<usize> {
    let mut order = Vec::new();
    let mut state = vec![0u8; design.specs.len()]; // 0 new, 1 open, 2 done
    let mut stack = vec![(design.top, 0usize)];
    state[design.top] = 1;
    while let Some((s, i)) = stack.pop() {
        let insts = &design.specs[s].insts;
        if i < insts.len() {
            stack.push((s, i + 1));
            let c = insts[i].spec;
            if state[c] == 0 {
                state[c] = 1;
                stack.push((c, 0));
            }
        } else {
            state[s] = 2;
            order.push(s);
        }
    }
    order
}

/// Resolve signal kinds and run the design-level checks.
pub fn link(design: &mut Design, config: &DesignConfig) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let order = bottom_up(design);
    for &s in &order {
        // Kinds from children's ports.
        let insts = design.specs[s].insts.clone();
        for inst in &insts {
            let child = &design.specs[inst.spec];
            let mut marks = Vec::new();
            for c in &inst.inputs {
                let Some(port) = child.port(&c.port) else {
                    continue;
                };
                let kind = child.var(port.var).kind;
                match (kind, c.bare) {
                    (SigKind::Data, Some(v)) => marks.push((v, SigKind::Data, c.span)),
                    (SigKind::Data, None) => {}
                    (k, Some(v)) => marks.push((v, k, c.span)),
                    (k, None) => diags.push(Diagnostic::error(
                        if k == SigKind::Clock { 401 } else { 409 },
                        c.span,
                        format!(
                            "{} port '{}' of instance '{}' must be connected to a signal, not an expression",
                            if k == SigKind::Clock { "clock" } else { "reset" },
                            c.port,
                            inst.name
                        ),
                    )),
                }
            }
            let spec = &mut design.specs[s];
            for (v, k, sp) in marks {
                let var = spec.var_mut(v);
                match k {
                    SigKind::Data => {
                        if var.data_read.is_none() {
                            var.data_read = Some(sp);
                        }
                    }
                    SigKind::Clock => {
                        if var.clock_use.is_none() {
                            var.clock_use = Some(sp);
                        }
                    }
                    SigKind::Reset => {
                        if var.reset_use.is_none() {
                            var.reset_use = Some(sp);
                        }
                    }
                }
            }
        }
        // Kinds of this module's signals, and the checks on them.
        let spec = &mut design.specs[s];
        let port_of: HashMap<VarId, Dir> = spec.ports.iter().map(|p| (p.var, p.dir)).collect();
        for i in 0..spec.vars.len() {
            let v = VarId(i as u32);
            let var = spec.var(v).clone();
            let is_input = port_of.get(&v) == Some(&Dir::In);
            if var.clock_use.is_some() && var.reset_use.is_some() {
                diags.push(Diagnostic::error(
                    100,
                    var.span,
                    format!("'{}' is used as both a clock and a reset", var.name),
                ));
                continue;
            }
            if let Some(cu) = var.clock_use {
                spec.var_mut(v).kind = SigKind::Clock;
                if !is_input {
                    diags.push(Diagnostic::error(
                        401,
                        cu,
                        format!("clock '{}' is not a top-level input port", var.name),
                    ));
                }
                if let Some(r) = var.data_read {
                    diags.push(Diagnostic::error(
                        402,
                        r,
                        format!("clock '{}' is used as data", var.name),
                    ));
                }
            }
            if let Some(ru) = var.reset_use {
                spec.var_mut(v).kind = SigKind::Reset;
                if !is_input {
                    diags.push(Diagnostic::error(
                        409,
                        ru,
                        format!("reset '{}' is not a top-level input port", var.name),
                    ));
                }
                if let Some(r) = var.data_read {
                    diags.push(Diagnostic::error(
                        408,
                        r,
                        format!("reset '{}' is used as data", var.name),
                    ));
                }
            }
            if var.local {
                continue;
            }
            let used = var.data_read.or(var.clock_use).or(var.reset_use);
            let is_output = port_of.get(&v) == Some(&Dir::Out);
            if var.driver == Driver::None {
                if is_output {
                    diags.push(Diagnostic::error(
                        302,
                        var.span,
                        format!("output port '{}' is never driven", var.name),
                    ));
                } else if let Some(r) = used {
                    diags.push(Diagnostic::error(
                        302,
                        r,
                        format!("'{}' is read but never driven", var.name),
                    ));
                }
            }
        }
    }

    // The top module: clocks and the design config.
    let top = &design.specs[design.top];
    let clocks: Vec<&Var> = top
        .ports
        .iter()
        .map(|p| top.var(p.var))
        .filter(|v| v.kind == SigKind::Clock)
        .collect();
    if clocks.len() > 1 {
        let names: Vec<&str> = clocks.iter().map(|v| v.name.as_str()).collect();
        diags.push(Diagnostic::error(
            404,
            clocks[1].span,
            format!(
                "more than one clock ({}) is not supported in v1",
                names.join(", ")
            ),
        ));
    }
    if let Some(want) = &config.clock
        && let Some(got) = clocks.first()
        && &got.name != want
    {
        diags.push(Diagnostic::error(
            405,
            got.span,
            format!(
                "config names clock '{want}', but the design is clocked by '{}'",
                got.name
            ),
        ));
    }
    if let Some(r) = &config.reset {
        match top.port(r) {
            Some(p) if p.dir == Dir::In => {
                if config.reset_async == Some(true) && top.var(p.var).kind != SigKind::Reset {
                    diags.push(Diagnostic::error(
                        411,
                        p.span,
                        format!(
                            "config says '{r}' is an asynchronous reset, but no process has it in its event control"
                        ),
                    ));
                }
            }
            _ => diags.push(Diagnostic::error(
                409,
                top.span,
                format!("declared reset '{r}' is not a top-level input port"),
            )),
        }
    }
    diags
}

/// Inline the hierarchy into one specialization. Names get the instance path
/// (`u_rx.state`). Clock and reset ports of children alias the parent's
/// signal; data ports become variables driven by the connection.
pub fn flatten(design: &Design) -> Spec {
    let top = &design.specs[design.top];
    let mut flat = Spec {
        module: top.module.clone(),
        key: top.key.clone(),
        span: top.span,
        ..Default::default()
    };
    // Instance path -> flat vars of the child's ports, by name.
    let mut port_vars: HashMap<String, HashMap<String, VarId>> = HashMap::new();
    // (flat var, instance path, child port) to resolve after inlining.
    let mut pending: Vec<(VarId, String, String)> = Vec::new();

    struct Job {
        spec: usize,
        path: String,
        /// Child input port var -> binding in the flat design.
        bindings: HashMap<VarId, Binding>,
    }
    #[derive(Clone, Copy)]
    enum Binding {
        Alias(VarId),
        Node(NodeId),
    }

    let mut jobs = vec![Job {
        spec: design.top,
        path: String::new(),
        bindings: HashMap::new(),
    }];
    while let Some(job) = jobs.pop() {
        let spec = &design.specs[job.spec];
        let prefix = if job.path.is_empty() {
            String::new()
        } else {
            format!("{}.", job.path)
        };
        let is_top = job.path.is_empty();
        // Vars first, so nodes can refer to them.
        let mut vmap: Vec<VarId> = Vec::with_capacity(spec.vars.len());
        for (i, v) in spec.vars.iter().enumerate() {
            if let Some(Binding::Alias(a)) = job.bindings.get(&VarId(i as u32)) {
                vmap.push(*a);
                continue;
            }
            let id = VarId(flat.vars.len() as u32);
            let mut nv = v.clone();
            nv.name = format!("{prefix}{}", v.name);
            nv.driver = Driver::None;
            flat.vars.push(nv);
            vmap.push(id);
        }
        // Memories and read ports.
        let mut mmap = Vec::new();
        for m in &spec.mems {
            mmap.push(MemId(flat.mems.len() as u32));
            let mut nm = m.clone();
            nm.name = format!("{prefix}{}", m.name);
            nm.writes.clear();
            flat.mems.push(nm);
        }
        let pbase = flat.mem_ports.len() as u32;
        // Nodes.
        let nbase = flat.graph.nodes.len() as u32;
        let nm = |n: NodeId| NodeId(n.0 + nbase);
        for node in &spec.graph.nodes {
            let op = match &node.op {
                Op::Const { .. } => node.op.clone(),
                Op::Var(v) => Op::Var(vmap[v.0 as usize]),
                Op::MemRead(p) => Op::MemRead(PortId(p.0 + pbase)),
                Op::Add(a, b) => Op::Add(nm(*a), nm(*b)),
                Op::Sub(a, b) => Op::Sub(nm(*a), nm(*b)),
                Op::Mul(a, b) => Op::Mul(nm(*a), nm(*b)),
                Op::DivU(a, b) => Op::DivU(nm(*a), nm(*b)),
                Op::DivS(a, b) => Op::DivS(nm(*a), nm(*b)),
                Op::ModU(a, b) => Op::ModU(nm(*a), nm(*b)),
                Op::ModS(a, b) => Op::ModS(nm(*a), nm(*b)),
                Op::And(v) => Op::And(v.iter().map(|n| nm(*n)).collect()),
                Op::Or(v) => Op::Or(v.iter().map(|n| nm(*n)).collect()),
                Op::Xor(v) => Op::Xor(v.iter().map(|n| nm(*n)).collect()),
                Op::Not(a) => Op::Not(nm(*a)),
                Op::Neg(a) => Op::Neg(nm(*a)),
                Op::Shl(a, b) => Op::Shl(nm(*a), nm(*b)),
                Op::ShrU(a, b) => Op::ShrU(nm(*a), nm(*b)),
                Op::ShrS(a, b) => Op::ShrS(nm(*a), nm(*b)),
                Op::Icmp(p, a, b) => Op::Icmp(*p, nm(*a), nm(*b)),
                Op::Mux(c, a, b) => Op::Mux(nm(*c), nm(*a), nm(*b)),
                Op::Concat(v) => Op::Concat(v.iter().map(|n| nm(*n)).collect()),
                Op::Extract(a, lo) => Op::Extract(nm(*a), *lo),
                Op::Replicate(a, n) => Op::Replicate(nm(*a), *n),
                Op::RedAnd(a) => Op::RedAnd(nm(*a)),
                Op::RedOr(a) => Op::RedOr(nm(*a)),
                Op::Parity(a) => Op::Parity(nm(*a)),
            };
            flat.graph.nodes.push(Node {
                op,
                width: node.width,
                span: node.span,
            });
        }
        for p in &spec.mem_ports {
            flat.mem_ports.push(MemPort {
                mem: mmap[p.mem.0 as usize],
                clock: vmap[p.clock.0 as usize],
                addr: nm(p.addr),
                span: p.span,
            });
        }
        for (m, mem) in spec.mems.iter().enumerate() {
            for w in &mem.writes {
                flat.mems[mmap[m].0 as usize].writes.push(MemWrite {
                    clock: vmap[w.clock.0 as usize],
                    addr: nm(w.addr),
                    data: nm(w.data),
                    enable: nm(w.enable),
                    span: w.span,
                });
            }
        }
        // Drivers.
        for (i, v) in spec.vars.iter().enumerate() {
            let fv = vmap[i];
            if let Some(b) = job.bindings.get(&VarId(i as u32)) {
                if let Binding::Node(n) = b {
                    flat.var_mut(fv).driver = Driver::Comb(*n);
                }
                continue;
            }
            let d = match &v.driver {
                Driver::None => Driver::None,
                Driver::Input => {
                    if is_top {
                        Driver::Input
                    } else {
                        // An input with no binding: unconnected (reported).
                        Driver::None
                    }
                }
                Driver::Comb(n) => Driver::Comb(nm(*n)),
                Driver::Reg(r) => Driver::Reg(Reg {
                    clock: vmap[r.clock.0 as usize],
                    next: nm(r.next),
                    reset: r.reset.as_ref().map(|rr| RegReset {
                        reset: vmap[rr.reset.0 as usize],
                        is_async: rr.is_async,
                        active_low: rr.active_low,
                        value: nm(rr.value),
                    }),
                }),
                Driver::InstOut { inst, port } => {
                    pending.push((
                        fv,
                        format!("{prefix}{}", spec.insts[*inst].name),
                        port.clone(),
                    ));
                    Driver::None
                }
            };
            flat.var_mut(fv).driver = d;
        }
        if is_top {
            for p in &spec.ports {
                flat.ports.push(Port {
                    name: p.name.clone(),
                    dir: p.dir,
                    var: vmap[p.var.0 as usize],
                    span: p.span,
                });
            }
        } else {
            let mut pv = HashMap::new();
            for p in &spec.ports {
                pv.insert(p.name.clone(), vmap[p.var.0 as usize]);
            }
            port_vars.insert(job.path.clone(), pv);
        }
        // Children, with bindings for their input ports.
        for inst in spec.insts.iter().rev() {
            let child = &design.specs[inst.spec];
            let mut bindings = HashMap::new();
            for c in &inst.inputs {
                let Some(port) = child.port(&c.port) else {
                    continue;
                };
                let kind = child.var(port.var).kind;
                let b = match (kind, c.bare) {
                    (SigKind::Clock | SigKind::Reset, Some(v)) => {
                        Binding::Alias(vmap[v.0 as usize])
                    }
                    _ => Binding::Node(nm(c.node)),
                };
                bindings.insert(port.var, b);
            }
            jobs.push(Job {
                spec: inst.spec,
                path: format!("{prefix}{}", inst.name),
                bindings,
            });
        }
    }
    // Parent variables driven by child outputs.
    for (fv, path, port) in pending {
        let Some(cv) = port_vars.get(&path).and_then(|m| m.get(&port)).copied() else {
            continue;
        };
        let w = flat.var(fv).width;
        let cw = flat.var(cv).width;
        let signed = flat.var(cv).signed;
        let sp = flat.var(fv).span;
        let n = flat.graph.var(cv, cw, sp);
        let n = flat.graph.resize(n, w, signed, sp);
        flat.var_mut(fv).driver = Driver::Comb(n);
    }
    flat
}

/// FE303: a combinational loop in the flat design.
pub fn check_comb_loops(flat: &Spec) -> Vec<Diagnostic> {
    // Graph: node -> operands; Var(v) node -> v's combinational driver.
    let n_nodes = flat.graph.nodes.len();
    let n_vars = flat.vars.len();
    // Ids: nodes are 0..n_nodes, vars are n_nodes..n_nodes + n_vars.
    let succ = |id: usize, out: &mut Vec<usize>| {
        out.clear();
        if id < n_nodes {
            match &flat.graph.nodes[id].op {
                Op::Var(v) => out.push(n_nodes + v.0 as usize),
                Op::Const { .. } | Op::MemRead(_) => {}
                Op::And(v) | Op::Or(v) | Op::Xor(v) | Op::Concat(v) => {
                    out.extend(v.iter().map(|n| n.0 as usize))
                }
                Op::Not(a)
                | Op::Neg(a)
                | Op::Extract(a, _)
                | Op::Replicate(a, _)
                | Op::RedAnd(a)
                | Op::RedOr(a)
                | Op::Parity(a) => out.push(a.0 as usize),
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
                | Op::Icmp(_, a, b) => {
                    out.push(a.0 as usize);
                    out.push(b.0 as usize);
                }
                Op::Mux(c, a, b) => {
                    out.push(c.0 as usize);
                    out.push(a.0 as usize);
                    out.push(b.0 as usize);
                }
            }
        } else {
            // Only a combinational driver continues the path: registers break
            // it (an asynchronous reset value is a constant).
            if let Driver::Comb(n) = &flat.vars[id - n_nodes].driver {
                out.push(n.0 as usize);
            }
        }
    };
    let total = n_nodes + n_vars;
    let mut color = vec![0u8; total];
    let mut diags = Vec::new();
    let mut buf = Vec::new();
    for start in n_nodes..total {
        if color[start] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, Vec<usize>, usize)> = Vec::new();
        succ(start, &mut buf);
        stack.push((start, buf.clone(), 0));
        color[start] = 1;
        while let Some((id, ss, i)) = stack.last_mut() {
            if *i < ss.len() {
                let next = ss[*i];
                *i += 1;
                match color[next] {
                    0 => {
                        color[next] = 1;
                        succ(next, &mut buf);
                        stack.push((next, buf.clone(), 0));
                    }
                    1 => {
                        // A cycle: the variables on the stack from `next`.
                        let pos = stack.iter().position(|(n, _, _)| *n == next).unwrap_or(0);
                        let mut names: Vec<String> = stack[pos..]
                            .iter()
                            .filter(|(n, _, _)| *n >= n_nodes)
                            .map(|(n, _, _)| flat.vars[n - n_nodes].name.clone())
                            .collect();
                        if let Some(first) = names.first().cloned() {
                            names.push(first);
                        }
                        let sp = if next >= n_nodes {
                            flat.vars[next - n_nodes].span
                        } else {
                            flat.graph.nodes[next].span
                        };
                        diags.push(Diagnostic::error(
                            303,
                            sp,
                            format!("combinational loop: {}", names.join(" -> ")),
                        ));
                        return diags;
                    }
                    _ => {}
                }
            } else {
                color[*id] = 2;
                stack.pop();
            }
        }
    }
    let _ = Span::UNKNOWN;
    diags
}
