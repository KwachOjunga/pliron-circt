//! Writing a fully mapped netlist as Verilog (`docs/netlist_dialect.md`, "The
//! Verilog netlist").

use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use pliron::{
    builtin::{op_interfaces::SymbolOpInterface, types::IntegerType},
    common_traits::Named,
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::{Op, verify_op},
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err, verify_error,
};

use super::{
    attributes::CellRefAttr,
    cell::CellOp,
    check::{NetlistForm, check_netlist},
    library::{CellDefOp, LibraryOp},
    tie::TieOp,
    verilog_names::{Scope, identifier},
};
use crate::{
    comb::{CombFn, ConcatOp, ExtractOp},
    hw::{
        ExternModuleOp, InstanceOp, ModuleOp, OutputOp,
        hierarchy::find_instance_cycle,
        ops::{Ports, module_ports, verify_instance_ports},
    },
    seq::{FromResetOp, ToResetOp},
};

/// Write `modules` as a structural Verilog netlist, for place and route.
///
/// The text has module headers, `wire` declarations and instances with named
/// connections, and no expression with an operator. Words are only at
/// ports. An `assign` appears only where an output port is one more name of a
/// net: an input that goes straight to an output, or a net at several outputs.
///
/// Every module must be fully mapped to `libraries`
/// ([`NetlistForm::Mapped`]), and the design complete: each instance is of one
/// of `modules` or `externs`. The cells and `externs` are used but not written.
///
/// The names of modules, ports and instances are kept exactly, and escaped if
/// needed. One that Verilog cannot hold is an error. A net takes the name of
/// the one output that it drives, or else its name in the IR, with a number if
/// that is taken. The same design always gives the same text.
pub fn write_verilog(
    ctx: &Context,
    modules: &[ModuleOp],
    externs: &[ExternModuleOp],
    libraries: &[LibraryOp],
) -> Result<String> {
    for module in modules {
        verify_op(module, ctx)?;
        check_netlist(ctx, module, libraries, NetlistForm::Mapped)?;
    }
    let mut design = Design {
        ctx,
        cells: HashMap::new(),
        ports: HashMap::new(),
        defined: HashMap::new(),
    };
    let externs = externs
        .iter()
        .map(|e| (e.get_symbol_name(ctx), e.get_operation()));
    let named = modules
        .iter()
        .map(|m| (m.get_symbol_name(ctx), m.get_operation()));
    for (name, op) in named.chain(externs) {
        if let Some(ports) = module_ports(ctx, op) {
            design.ports.insert(name.clone(), ports?);
        }
        if design.defined.insert(name.clone(), None).is_some() {
            let loc = op.deref(ctx).loc();
            return verify_err!(loc, "module @{} is defined more than once", name);
        }
    }
    design.check_hierarchy(modules)?;
    for library in libraries {
        let name = library.get_symbol_name(ctx);
        for cell in library.cells(ctx) {
            let reference = CellRefAttr {
                library: name.clone(),
                cell: cell.get_symbol_name(ctx),
            };
            design.cells.insert(reference, cell);
        }
    }

    let mut text = String::new();
    for (index, module) in modules.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        design.module(module, &mut text)?;
    }
    Ok(text)
}

/// One bit of a value that is not made of other values: an input port, or a
/// result of a cell, a tie or an instance.
type Net = (Value, usize);

/// The connections of one instance.
struct Part {
    loc: Location,
    /// The module or cell.
    kind: String,
    name: String,
    /// The name of each port, with its nets from the highest bit down. One
    /// without nets is open.
    connections: Vec<(String, Vec<Net>)>,
}

struct Design<'a> {
    ctx: &'a Context,
    cells: HashMap<CellRefAttr, CellDefOp>,
    ports: HashMap<Identifier, Ports>,
    /// Where each name of a definition comes from: a library, or the design.
    /// In Verilog they share one space.
    defined: HashMap<Identifier, Option<Identifier>>,
}

impl Design<'_> {
    /// Fail unless each instance fits a module that is given, and no module has
    /// an instance of itself, directly or through others.
    fn check_hierarchy(&self, modules: &[ModuleOp]) -> Result<()> {
        let ctx = self.ctx;
        let names = modules.iter().map(|m| m.get_symbol_name(ctx));
        let indices: HashMap<Identifier, usize> = names.zip(0..).collect();
        let mut callees = Vec::new();
        for module in modules {
            let mut called = Vec::new();
            for op in module.get_body(ctx).deref(ctx).iter(ctx) {
                let Some(instance) = Operation::get_op::<InstanceOp>(op, ctx) else {
                    continue;
                };
                let name: Identifier = instance.module_name(ctx)?.into();
                let Some(ports) = self.ports.get(&name) else {
                    let loc = instance.loc(ctx);
                    return verify_err!(loc, "hw.instance refers to unknown module @{}", name);
                };
                verify_instance_ports(&op.deref(ctx), ctx, ports)?;
                called.extend(indices.get(&name));
            }
            callees.push(called);
        }
        let cycle = find_instance_cycle(&callees).and_then(|c| modules.get(*c.first()?));
        if let Some(module) = cycle {
            return verify_err!(
                module.loc(ctx),
                "module @{} has an instance of itself, directly or through others",
                module.get_symbol_name(ctx)
            );
        }
        Ok(())
    }

    fn module(&mut self, module: &ModuleOp, text: &mut String) -> Result<()> {
        let ctx = self.ctx;
        let loc = module.loc(ctx);
        let ports = module.ports(ctx)?;
        let body = module.get_body(ctx);

        let mut scope = Scope::default();
        let mut header = Vec::new();
        let inputs = ports.inputs.iter().map(|p| ("input", p));
        for (direction, port) in inputs.chain(ports.outputs.iter().map(|p| ("output", p))) {
            // The verifier of hw.module has checked that these are unique.
            scope.take(port.name.as_ref());
            let range = match width(ctx, port.ty) {
                1 => String::new(),
                n => format!(" [{}:0]", n.saturating_sub(1)),
            };
            let name = identifier(port.name.as_ref(), &loc)?;
            header.push(format!("  {direction}{range} {name}"));
        }
        let mut names: HashMap<Net, String> = HashMap::new();
        for (port, value) in ports.inputs.iter().zip(body.deref(ctx).arguments()) {
            let bits = port_bits(port.name.as_ref(), width(ctx, port.ty), &loc)?;
            names.extend(
                bits.into_iter()
                    .enumerate()
                    .map(|(i, bit)| ((value, i), bit)),
            );
        }

        let mut parts = Vec::new();
        let mut outputs: Vec<Net> = Vec::new();
        for op in body.deref(ctx).iter(ctx) {
            if Operation::is_op::<OutputOp>(op, ctx) {
                for value in op.deref(ctx).operands() {
                    outputs.extend(self.nets(value)?);
                }
            }
            parts.extend(self.part(op)?);
        }
        for part in &parts {
            if !scope.take(&part.name) {
                return verify_err!(
                    part.loc.clone(),
                    "instance '{}' has the name of a port",
                    part.name
                );
            }
        }

        // A net at one output is the port itself. One at several stays a wire, as
        // `assign y[1] = y[0]` would look like a cycle to tools that see words.
        let mut readers: HashMap<Net, usize> = HashMap::new();
        for net in &outputs {
            let count = readers.entry(*net).or_default();
            *count = count.saturating_add(1);
        }
        let mut aliases = Vec::new();
        let mut port_names = Vec::new();
        for port in &ports.outputs {
            port_names.extend(port_bits(port.name.as_ref(), width(ctx, port.ty), &loc)?);
        }
        for (port, net) in port_names.into_iter().zip(&outputs) {
            if names.contains_key(net) || readers.get(net) != Some(&1) {
                aliases.push((port, *net));
            } else {
                names.insert(*net, port);
            }
        }

        let used = self.used_nets(module, outputs)?;
        let mut wires = Vec::new();
        let mut next = 0usize;
        for part in &mut parts {
            for (_, nets) in &mut part.connections {
                // An output that nothing reads is left open.
                if nets.iter().all(|n| !used.contains(n)) {
                    nets.clear();
                }
                // The lowest bit gets its name first.
                for net in nets.iter().rev() {
                    if names.contains_key(net) {
                        continue;
                    }
                    let name = match net.0.given_name(ctx) {
                        Some(name) if width(ctx, net.0.get_type(ctx)) == 1 => {
                            scope.take_like(name.as_ref())
                        }
                        Some(name) => scope.take_like(&format!("{name}_{}", net.1)),
                        None => scope.take_numbered(&mut next),
                    };
                    let name = identifier(&name, &part.loc)?;
                    wires.push(name.clone());
                    names.insert(*net, name);
                }
            }
        }

        let name = identifier(module.get_symbol_name(ctx).as_ref(), &loc)?;
        let header = header.join(",\n");
        let space = if header.is_empty() { "" } else { "\n" };
        let mut lines = vec![format!("module {name} ({space}{header}{space});")];
        lines.extend(wires.iter().map(|w| format!("  wire {w};")));
        for part in &parts {
            lines.push(part.text(&names)?);
        }
        for (port, net) in &aliases {
            lines.push(format!(
                "  assign {port} = {};",
                name_of(&names, net, &loc)?
            ));
        }
        lines.push("endmodule".to_string());
        for line in lines {
            // Writing to a string cannot fail.
            let _ = writeln!(text, "{line}");
        }
        Ok(())
    }

    /// The instance that `op` makes, if it makes one.
    fn part(&mut self, op: Ptr<Operation>) -> Result<Option<Part>> {
        let ctx = self.ctx;
        let loc = op.deref(ctx).loc();
        let results: Vec<Value> = op.deref(ctx).results().collect();
        let mut connections = Vec::new();
        let (kind, name) = if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
            let (kind, def) = self.cell(&cell.cell(ctx)?, &loc)?;
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let inputs = def.inputs(ctx)?.into_iter().zip(operands);
            for (pin, value) in inputs.chain(def.outputs(ctx)?.into_iter().zip(results)) {
                connections.push((String::from(pin.name), self.nets_down(value)?));
            }
            (kind, cell.instance(ctx)?)
        } else if let Some(tie) = Operation::get_op::<TieOp>(op, ctx) {
            let (Some(cell), Some(name)) = (tie.cell(ctx), tie.instance(ctx)) else {
                return verify_err!(loc, "netlist.tie has no cell");
            };
            let (kind, def) = self.cell(&cell, &loc)?;
            let driver = tie.pin(ctx, &def)?;
            for pin in def.outputs(ctx)? {
                let pin = String::from(pin.name);
                let nets = if Some(&pin) == driver.as_ref() {
                    self.nets_down(tie.result(ctx))?
                } else {
                    vec![]
                };
                connections.push((pin, nets));
            }
            (kind, name)
        } else if let Some(instance) = Operation::get_op::<InstanceOp>(op, ctx) {
            let kind: Identifier = instance.module_name(ctx)?.into();
            let Some(ports) = self.ports.get(&kind) else {
                return verify_err!(loc, "hw.instance refers to unknown module @{}", kind);
            };
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let values = operands.into_iter().chain(results);
            for (port, value) in ports.inputs.iter().chain(&ports.outputs).zip(values) {
                connections.push((port.name.to_string(), self.nets_down(value)?));
            }
            (kind.to_string(), String::from(instance.instance_name(ctx)?))
        } else {
            return Ok(None);
        };
        Ok(Some(Part {
            loc,
            kind,
            name,
            connections,
        }))
    }

    /// The cell that `reference` names. Fail if its name already means another
    /// definition.
    fn cell(&mut self, reference: &CellRefAttr, loc: &Location) -> Result<(String, CellDefOp)> {
        let Some(def) = self.cells.get(reference) else {
            return verify_err!(loc.clone(), "cell {} is unknown", reference.cell);
        };
        let library = Some(reference.library.clone());
        let first = self.defined.entry(reference.cell.clone());
        if *first.or_insert_with(|| library.clone()) != library {
            return verify_err!(
                loc.clone(),
                "the name '{}' of a cell of @{} is also that of a module or of another cell",
                reference.cell,
                reference.library
            );
        }
        Ok((reference.cell.to_string(), *def))
    }

    /// The nets that the instances and the outputs of `module` read.
    fn used_nets(&self, module: &ModuleOp, outputs: Vec<Net>) -> Result<HashSet<Net>> {
        let ctx = self.ctx;
        let mut used: HashSet<Net> = outputs.into_iter().collect();
        for op in module.get_body(ctx).deref(ctx).iter(ctx) {
            if Operation::is_op::<CellOp>(op, ctx) || Operation::is_op::<InstanceOp>(op, ctx) {
                for value in op.deref(ctx).operands() {
                    used.extend(self.nets(value)?);
                }
            }
        }
        Ok(used)
    }

    /// The nets of `value`, from the lowest bit up.
    fn nets(&self, value: Value) -> Result<Vec<Net>> {
        let width = width(self.ctx, value.get_type(self.ctx));
        (0..width).map(|bit| self.net(value, bit)).collect()
    }

    /// The nets of `value`, from the highest bit down.
    fn nets_down(&self, value: Value) -> Result<Vec<Net>> {
        let mut nets = self.nets(value)?;
        nets.reverse();
        Ok(nets)
    }

    /// Follow the wiring from bit `bit` of `value` to the net.
    fn net(&self, mut value: Value, mut bit: usize) -> Result<Net> {
        let ctx = self.ctx;
        while let Some(op) = value.defining_op() {
            if Operation::is_op::<FromResetOp>(op, ctx) || Operation::is_op::<ToResetOp>(op, ctx) {
                value = op.deref(ctx).get_operand(0);
            } else if let Some(extract) = Operation::get_op::<ExtractOp>(op, ctx) {
                let Ok(CombFn::Extract { low_bit, .. }) = CombFn::decode(ctx, op) else {
                    return verify_err!(op.deref(ctx).loc(), "comb.extract without its bits");
                };
                bit = bit.saturating_add(low_bit);
                value = extract.val(ctx);
            } else if Operation::is_op::<ConcatOp>(op, ctx) {
                // The first operand is the highest.
                let operands: Vec<Value> = op.deref(ctx).operands().collect();
                let mut part = None;
                for operand in operands.into_iter().rev() {
                    let width = width(ctx, operand.get_type(ctx));
                    if bit < width {
                        part = Some(operand);
                        break;
                    }
                    bit = bit.saturating_sub(width);
                }
                value = part.ok_or_else(|| {
                    verify_error!(op.deref(ctx).loc(), "comb.concat is too narrow")
                })?;
            } else {
                break;
            }
        }
        Ok((value, bit))
    }
}

impl Part {
    fn text(&self, names: &HashMap<Net, String>) -> Result<String> {
        let mut connections = Vec::new();
        for (port, nets) in &self.connections {
            let mut bits = Vec::new();
            for net in nets {
                bits.push(name_of(names, net, &self.loc)?);
            }
            let net = match bits.as_slice() {
                [] => String::new(),
                [net] => net.to_string(),
                bits => format!("{{{}}}", bits.join(", ")),
            };
            connections.push(format!(".{}({net})", identifier(port, &self.loc)?));
        }
        Ok(format!(
            "  {} {} ({});",
            identifier(&self.kind, &self.loc)?,
            identifier(&self.name, &self.loc)?,
            connections.join(", ")
        ))
    }
}

/// The name of `net`. Each net with a driver and a reader has one.
fn name_of<'a>(names: &'a HashMap<Net, String>, net: &Net, loc: &Location) -> Result<&'a str> {
    let name = names.get(net).map(String::as_str);
    name.ok_or_else(|| verify_error!(loc.clone(), "a net has no driver in the netlist"))
}

/// The number of bits of a type that [`check_netlist`] allows on a net.
fn width(ctx: &Context, ty: TypeHandle) -> usize {
    let ty = ty.deref(ctx);
    ty.downcast_ref::<IntegerType>()
        .map_or(1, |t| t.width() as usize)
}

/// The bits of a port, from the lowest up.
fn port_bits(name: &str, width: usize, loc: &Location) -> Result<Vec<String>> {
    let name = identifier(name, loc)?;
    Ok(match width {
        1 => vec![name],
        _ => (0..width).map(|bit| format!("{name}[{bit}]")).collect(),
    })
}
