//! A compact, human-readable rendering of an imported module.
//!
//! pliron's generic printer spells out every op's full type signature, its
//! attribute dictionary and empty region brackets. This printer writes the
//! same IR one short line per op, for reading only (nothing parses it back):
//!
//! ```text
//! module counter(in clk: clock, in rst: reset, in en: i1, out count: i4, out wrap: i1)
//!   count: i4 = reg(clk, next = %0, reset = rst sync active_high -> 4'd0)
//!   %0: i4 = add count, 4'd1
//!   ...
//!   out count = count, wrap = wrap
//! ```
//!
//! - Ports keep their names. An `hw.wire` names its value, and the single-use
//!   op that drives it is printed on the wire's line.
//! - Constants are written inline as sized literals. A value chosen for a
//!   source `x` is marked `/*x*/`.
//! - Registers and memories (the state) come first, then the logic, then the
//!   outputs. The body is a graph region, so the order carries no meaning.
//! - An op with no compact form is printed in pliron's generic syntax.

use crate::graph::bits_of;
use pliron::{
    builtin::{
        attributes::{BoolAttr, IntegerAttr},
        op_interfaces::SymbolOpInterface,
        types::IntegerType,
    },
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    operation::Operation,
    printable::Printable,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    comb::{ExtractOp, ICmpOp, ReplicateOp},
    hw::{ConstantOp, InstanceOp, ModuleOp, WireOp},
    seq::{ClockType, FirRegOp, HLMemOp, MemoryType, ResetType},
};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Render `module` compactly. See the module documentation.
pub fn render_compact(ctx: &Context, module: &ModuleOp) -> String {
    Printer::new(ctx, module, HashMap::new()).run()
}

/// Render a design (several modules, as `--keep-hierarchy` emits them),
/// separated by blank lines. An `hw.instance` prints its connections with
/// the callee's port names:
///
/// ```text
/// u_rx: uart_rx(clk = clk, rst_n = rst_n, rx = rx)
/// rx_valid: i1 = u_rx.valid
/// ```
pub fn render_compact_design(ctx: &Context, modules: &[ModuleOp]) -> String {
    let mut callees = HashMap::new();
    for m in modules {
        if let Ok(p) = m.ports(ctx) {
            let ins = p.inputs.iter().map(|f| f.name.to_string()).collect();
            let outs = p.outputs.iter().map(|f| f.name.to_string()).collect();
            callees.insert(m.get_symbol_name(ctx).to_string(), (ins, outs));
        }
    }
    modules
        .iter()
        .map(|m| Printer::new(ctx, m, callees.clone()).run())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Input and output port names of each module, by module name.
type Callees = HashMap<String, (Vec<String>, Vec<String>)>;

struct Printer<'c> {
    ctx: &'c Context,
    module: &'c ModuleOp,
    names: HashMap<Value, String>,
    /// Ops printed on another op's line (a wire's driver).
    absorbed: HashMap<Ptr<Operation>, ()>,
    next: usize,
    callees: Callees,
}

fn op_name(ctx: &Context, op: Ptr<Operation>) -> String {
    Operation::get_opid(op, ctx).to_string()
}

fn is_state(name: &str) -> bool {
    matches!(name, "seq.compreg" | "seq.firreg" | "seq.hlmem")
}

impl<'c> Printer<'c> {
    fn new(ctx: &'c Context, module: &'c ModuleOp, callees: Callees) -> Self {
        Printer {
            ctx,
            module,
            names: HashMap::new(),
            absorbed: HashMap::new(),
            next: 0,
            callees,
        }
    }

    /// `(instance name, module name)` of an `hw.instance`.
    fn instance(&self, op: Ptr<Operation>) -> Option<(String, String)> {
        let i = Operation::get_op::<InstanceOp>(op, self.ctx)?;
        let inst = String::from(i.instance_name(self.ctx).ok()?);
        let module: Identifier = i.module_name(self.ctx).ok()?.into();
        Some((inst, module.to_string()))
    }

    /// The line for an `hw.instance`: `u: m(a = x, b = y)`.
    fn instance_line(&self, op: Ptr<Operation>) -> String {
        let (inst, module) = self.instance(op).unwrap_or_default();
        let args = self.operands(op);
        let names = self
            .callees
            .get(&module)
            .map(|c| c.0.clone())
            .unwrap_or_default();
        let conns: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(i, a)| match names.get(i) {
                Some(n) => format!("{n} = {a}"),
                None => a.clone(),
            })
            .collect();
        format!("{inst}: {module}({})", conns.join(", "))
    }

    fn ty(&self, t: TypeHandle) -> String {
        let t = t.deref(self.ctx);
        if let Some(i) = t.downcast_ref::<IntegerType>() {
            format!("i{}", i.width())
        } else if t.downcast_ref::<ClockType>().is_some() {
            "clock".to_string()
        } else if t.downcast_ref::<ResetType>().is_some() {
            "reset".to_string()
        } else if let Some(m) = t.downcast_ref::<MemoryType>() {
            format!("mem<{} x {}>", m.depth(), self.ty(m.element_type()))
        } else {
            drop(t);
            "?".to_string()
        }
    }

    fn value_ty(&self, v: Value) -> String {
        self.ty(v.get_type(self.ctx))
    }

    /// The constant an op defines, as a sized literal, if it is one.
    fn literal(&self, op: Ptr<Operation>) -> Option<String> {
        let c = Operation::get_op::<ConstantOp>(op, self.ctx)?;
        let attr: IntegerAttr = c.get_attr_value(self.ctx)?.clone();
        let v: APInt = attr.value();
        let w = v.bw();
        let text = if w <= 64 {
            let mut u = 0u64;
            for (i, b) in bits_of(&v).iter().enumerate() {
                u |= (*b as u64) << i;
            }
            format!("{w}'d{u}")
        } else {
            format!("{w}'h{}", v.to_string_unsigned(16).to_lowercase())
        };
        let key: Identifier = "x_assumed".try_into().ok()?;
        let x = op
            .deref(self.ctx)
            .attributes
            .get::<BoolAttr>(&key)
            .is_some();
        Some(if x { format!("{text}/*x*/") } else { text })
    }

    /// How an operand is written: its name, or an inline constant.
    fn operand(&self, v: Value) -> String {
        if let Some(n) = self.names.get(&v) {
            return n.clone();
        }
        if let Some(op) = v.defining_op()
            && let Some(l) = self.literal(op)
        {
            return l;
        }
        // Not reached for IR the importer emits.
        "<?>".to_string()
    }

    fn operands(&self, op: Ptr<Operation>) -> Vec<String> {
        op.deref(self.ctx)
            .operands()
            .map(|v| self.operand(v))
            .collect()
    }

    fn fresh(&mut self) -> String {
        let n = format!("%{}", self.next);
        self.next += 1;
        n
    }

    /// The right-hand side of an op's line.
    fn expr(&self, op: Ptr<Operation>) -> String {
        let name = op_name(self.ctx, op);
        let o = self.operands(op);
        let short = name.split_once('.').map_or(name.as_str(), |(_, n)| n);
        match name.as_str() {
            "comb.add" | "comb.sub" | "comb.mul" | "comb.divu" | "comb.divs" | "comb.modu"
            | "comb.mods" | "comb.and" | "comb.or" | "comb.xor" | "comb.shl" | "comb.shru"
            | "comb.shrs" | "comb.not" | "comb.neg" | "comb.all" | "comb.any" | "comb.parity" => {
                format!("{short} {}", o.join(", "))
            }
            "comb.icmp" => {
                let pred = Operation::get_op::<ICmpOp>(op, self.ctx)
                    .and_then(|i| {
                        i.get_attr_predicate(self.ctx)
                            .map(|p| String::from(p.clone()))
                    })
                    .unwrap_or_else(|| "?".to_string());
                format!("icmp {pred} {}", o.join(", "))
            }
            "comb.mux" => format!("mux {} ? {} : {}", o[0], o[1], o[2]),
            "comb.concat" => format!("{{{}}}", o.join(", ")),
            "comb.extract" => {
                let lo = Operation::get_op::<ExtractOp>(op, self.ctx)
                    .and_then(|e| {
                        e.get_attr_extract_low_bit(self.ctx)
                            .map(|a| a.value().to_u64())
                    })
                    .unwrap_or(0);
                let w = self.result_width(op);
                if w == 1 {
                    format!("{}[{lo}]", o[0])
                } else {
                    format!("{}[{}:{lo}]", o[0], lo + w - 1)
                }
            }
            "comb.replicate" => {
                let n = Operation::get_op::<ReplicateOp>(op, self.ctx)
                    .and_then(|r| r.get_attr_count(self.ctx).map(|a| a.value().to_u64()))
                    .unwrap_or(0);
                format!("{{{n}{{{}}}}}", o[0])
            }
            "seq.compreg" => format!("reg({}, next = {})", o[0], o[1]),
            "seq.firreg" => {
                let f = Operation::get_op::<FirRegOp>(op, self.ctx);
                let is_async = f
                    .as_ref()
                    .and_then(|f| {
                        f.get_attr_is_async_reset(self.ctx)
                            .map(|a| bool::from(a.clone()))
                    })
                    .unwrap_or(false);
                let pol = f
                    .and_then(|f| {
                        f.get_attr_reset_polarity(self.ctx)
                            .map(|p| String::from(p.clone()))
                    })
                    .unwrap_or_else(|| "?".to_string());
                format!(
                    "reg({}, next = {}, reset = {} {} {pol} -> {})",
                    o[0],
                    o[1],
                    o[2],
                    if is_async { "async" } else { "sync" },
                    o[3]
                )
            }
            "seq.hlmem" => {
                let policies = Operation::get_op::<HLMemOp>(op, self.ctx)
                    .and_then(|m| {
                        let read = String::from(m.read_during_write(self.ctx).ok()?);
                        let write = String::from(m.write_conflict(self.ctx).ok()?);
                        Some(format!("{read} {write}"))
                    })
                    .unwrap_or_else(|| "?".to_string());
                format!("memory {policies}")
            }
            "seq.hlmem_read" => format!("{}[{}] @{}", o[1], o[2], o[0]),
            "hw.wire" => o[0].clone(),
            _ => format!("{}", op.deref(self.ctx).disp(self.ctx)),
        }
    }

    fn result_width(&self, op: Ptr<Operation>) -> u64 {
        let r = op.deref(self.ctx).get_result(0);
        let t = r.get_type(self.ctx);
        let t = t.deref(self.ctx);
        t.downcast_ref::<IntegerType>()
            .map_or(0, |i| i.width() as u64)
    }

    fn run(mut self) -> String {
        let ctx = self.ctx;
        let body = self.module.get_body(ctx);
        let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
        let mut out = String::new();

        // Header, and port names for the block arguments.
        let ports = self.module.ports(ctx).ok();
        let mut header = Vec::new();
        if let Some(p) = &ports {
            for (i, f) in p.inputs.iter().enumerate() {
                let arg = self.module.get_input(ctx, i);
                self.names.insert(arg, f.name.to_string());
                header.push(format!("in {}: {}", f.name, self.ty(f.ty)));
            }
            for f in &p.outputs {
                header.push(format!("out {}: {}", f.name, self.ty(f.ty)));
            }
        }
        let _ = writeln!(
            out,
            "module {}({})",
            self.module.get_symbol_name(ctx),
            header.join(", ")
        );

        // Instance results are named `instance.port`.
        for &op in &ops {
            let Some((inst, module)) = self.instance(op) else {
                continue;
            };
            let outs = self
                .callees
                .get(&module)
                .map(|c| c.1.clone())
                .unwrap_or_default();
            let results: Vec<Value> = op.deref(ctx).results().collect();
            for (i, r) in results.into_iter().enumerate() {
                let port = outs.get(i).cloned().unwrap_or_else(|| format!("out{i}"));
                self.names.insert(r, format!("{inst}.{port}"));
            }
        }

        // Wires name their values; a wire's single-use driver is printed on
        // the wire's line, under the wire's name.
        for &op in &ops {
            let Some(w) = Operation::get_op::<WireOp>(op, ctx) else {
                continue;
            };
            let name = w.name(ctx).map(String::from).unwrap_or_default();
            self.names.insert(w.result(ctx), name.clone());
            let input = w.input(ctx);
            if let Some(d) = input.defining_op()
                && input.num_uses(ctx) == 1
                && self.literal(d).is_none()
                && Operation::get_op::<WireOp>(d, ctx).is_none()
                && Operation::get_op::<InstanceOp>(d, ctx).is_none()
            {
                self.names.insert(input, name);
                self.absorbed.insert(d, ());
            }
        }

        // Print order: state, then logic, then the outputs.
        let printed: Vec<Ptr<Operation>> = ops
            .iter()
            .copied()
            .filter(|op| {
                let n = op_name(ctx, *op);
                n != "hw.output" && n != "hw.constant" && !self.absorbed.contains_key(op)
            })
            .collect();
        let mut order: Vec<Ptr<Operation>> = Vec::new();
        let state_of = |op: Ptr<Operation>| -> bool {
            if is_state(&op_name(ctx, op)) {
                return true;
            }
            // A wire whose driver is a register.
            Operation::get_op::<WireOp>(op, ctx)
                .and_then(|w| w.input(ctx).defining_op())
                .is_some_and(|d| is_state(&op_name(ctx, d)))
        };
        order.extend(printed.iter().copied().filter(|op| state_of(*op)));
        order.extend(printed.iter().copied().filter(|op| !state_of(*op)));

        // Names for the remaining results, in print order.
        for &op in &order {
            let results: Vec<Value> = op.deref(ctx).results().collect();
            for r in results {
                if !self.names.contains_key(&r) {
                    let n = self.fresh();
                    self.names.insert(r, n);
                }
            }
        }

        for &op in &order {
            let name = op_name(ctx, op);
            if name == "hw.instance" {
                let _ = writeln!(out, "  {}", self.instance_line(op));
                continue;
            }
            if name == "seq.hlmem_write" {
                let o = self.operands(op);
                let _ = writeln!(
                    out,
                    "  {}[{}] <= {} if {} @{}",
                    o[1], o[2], o[3], o[4], o[0]
                );
                continue;
            }
            let rhs = match Operation::get_op::<WireOp>(op, ctx) {
                // A wire with an absorbed driver shows that driver.
                Some(w) => {
                    let input = w.input(ctx);
                    match input.defining_op() {
                        Some(d) if self.absorbed.contains_key(&d) => self.expr(d),
                        _ => self.operand(input),
                    }
                }
                None => self.expr(op),
            };
            let results: Vec<Value> = op.deref(ctx).results().collect();
            match results.first() {
                Some(r) => {
                    let _ = writeln!(out, "  {}: {} = {rhs}", self.names[r], self.value_ty(*r));
                }
                None => {
                    let _ = writeln!(out, "  {rhs}");
                }
            }
        }

        // Outputs.
        if let Some(term) = ops
            .iter()
            .copied()
            .find(|op| op_name(ctx, *op) == "hw.output")
        {
            let vals = self.operands(term);
            let names: Vec<String> = ports
                .as_ref()
                .map(|p| p.outputs.iter().map(|f| f.name.to_string()).collect())
                .unwrap_or_default();
            let pairs: Vec<String> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| match names.get(i) {
                    Some(n) if n == v => n.clone(),
                    Some(n) => format!("{n} = {v}"),
                    None => v.clone(),
                })
                .collect();
            let _ = writeln!(out, "  out {}", pairs.join(", "));
        }
        out
    }
}
