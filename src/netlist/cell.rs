//! `netlist.cell`: one instance of a library cell.

use pliron::{
    builtin::{
        attributes::{BoolAttr, StringAttr},
        op_interfaces::{
            NRegionsInterface, SymbolOpInterface, SymbolTableInterface, SymbolUserOpInterface,
        },
    },
    common_traits::Verify,
    context::{Context, Ptr},
    derive::{op_interface_impl, pliron_op},
    identifier::Identifier,
    location::Located,
    op::Op,
    operation::Operation,
    printable::Printable,
    result::Result,
    symbol_table::SymbolTableCollection,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use super::{
    attributes::{CellRefAttr, Pin, PinDirection},
    library::{CellDefOp, LibraryOp},
};
use crate::{attr_utils::required_attr, state_boundary::StateBoundaryInterface};

/// One instance of a library cell, with a net on each of its pins.
///
/// There is an operand for each input pin and a result for each output pin, in
/// the order of the definition. Supply pins have none.
///
/// Two instances with equal inputs are two physical objects: this op is not
/// pure, and no pass may merge or remove instances unless it was asked to.
///
/// `instance` is the identity of the object. The definition is looked up when
/// a symbol table that holds the library is verified. Without one,
/// [`check_netlist`](super::check_netlist) does it.
#[pliron_op(
    name = "netlist.cell",
    format,
    interfaces = [NRegionsInterface<0>],
    attributes = (cell: CellRefAttr, instance: StringAttr, dont_touch: BoolAttr),
)]
pub struct CellOp;

impl Verify for CellOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        self.cell(ctx)?;
        if self.instance(ctx)?.is_empty() {
            return verify_err!(self.loc(ctx), "netlist.cell instance must not be empty");
        }
        Ok(())
    }
}

#[op_interface_impl]
impl SymbolUserOpInterface for CellOp {
    fn verify_symbol_uses(
        &self,
        ctx: &Context,
        symbol_tables: &mut SymbolTableCollection,
    ) -> Result<()> {
        let def = resolve(ctx, self.get_operation(), &self.cell(ctx)?, symbol_tables)?;
        self.verify_against(ctx, &def)
    }

    fn used_symbols(&self, ctx: &Context) -> Vec<Identifier> {
        self.cell(ctx).map(|c| c.library).into_iter().collect()
    }
}

/// Whether a path through a cell is combinational depends on its definition,
/// which this op does not know. So the cycle check of `hw.module` does not
/// follow any, and [`check_netlist`](super::check_netlist) looks for cycles
/// with the library at hand. The other choice would reject each flop that
/// feeds itself.
#[op_interface_impl]
impl StateBoundaryInterface for CellOp {
    fn breaks_path(&self, _ctx: &Context, _index: usize) -> bool {
        true
    }
}

impl CellOp {
    /// Create an instance of `def`, which is in `library`. The results have the
    /// types of its output pins.
    pub fn new(
        ctx: &mut Context,
        library: &LibraryOp,
        def: &CellDefOp,
        instance: &str,
        inputs: Vec<Value>,
    ) -> Result<Self> {
        let outputs = def.outputs(ctx)?;
        let results = outputs.iter().map(|p| p.kind.net_type(ctx)).collect();
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, results, inputs, vec![], 0);
        let cell = CellOp { op };
        let reference = CellRefAttr {
            library: library.get_symbol_name(ctx),
            cell: def.get_symbol_name(ctx),
        };
        cell.set_attr_cell(ctx, reference);
        cell.set_attr_instance(ctx, instance.to_string().into());
        Ok(cell)
    }

    /// The definition this is an instance of.
    pub fn cell(&self, ctx: &Context) -> Result<CellRefAttr> {
        required_attr(self, ctx, self.get_attr_cell(ctx), "cell")
    }

    /// The name of the instance.
    pub fn instance(&self, ctx: &Context) -> Result<String> {
        required_attr(self, ctx, self.get_attr_instance(ctx), "instance").map(String::from)
    }

    /// Whether sizing and buffering must leave this instance as it is.
    pub fn is_dont_touch(&self, ctx: &Context) -> bool {
        self.get_attr_dont_touch(ctx)
            .is_some_and(|d| bool::from(d.clone()))
    }

    /// The nets on the output pins.
    pub fn results(&self, ctx: &Context) -> Vec<Value> {
        self.get_operation().deref(ctx).results().collect()
    }

    /// Fail unless the nets match the pins of `def`.
    pub(super) fn verify_against(&self, ctx: &Context, def: &CellDefOp) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let bidirectional = |p: &Pin| p.direction == PinDirection::Inout && !p.kind.is_supply();
        if let Some(pin) = def.pins(ctx)?.iter().find(|p| bidirectional(p)) {
            return verify_err!(
                op.loc(),
                "cell {} cannot be instantiated: its pin '{}' is inout",
                def.get_symbol_name(ctx),
                pin.name.as_ref()
            );
        }
        let operands: Vec<TypeHandle> = op.operands().map(|v| v.get_type(ctx)).collect();
        let results: Vec<TypeHandle> = op.results().map(|v| v.get_type(ctx)).collect();
        for (what, pins, nets) in [
            ("input", def.inputs(ctx)?, operands),
            ("output", def.outputs(ctx)?, results),
        ] {
            if pins.len() != nets.len() {
                let names: Vec<&str> = pins.iter().map(|p| p.name.as_ref()).collect();
                return verify_err!(
                    op.loc(),
                    "cell {} has {} {} pins ({}), but the instance has {} nets for them",
                    def.get_symbol_name(ctx),
                    pins.len(),
                    what,
                    names.join(", "),
                    nets.len()
                );
            }
            for (pin, net) in pins.iter().zip(nets) {
                let expected = pin.kind.net_type(ctx);
                if net != expected {
                    return verify_err!(
                        op.loc(),
                        "{} pin '{}' of cell {} needs a net of type {}, found {}",
                        what,
                        pin.name.as_ref(),
                        def.get_symbol_name(ctx),
                        expected.disp(ctx),
                        net.disp(ctx)
                    );
                }
            }
        }
        Ok(())
    }
}

/// Look up the definition that `user` refers to.
pub(super) fn resolve(
    ctx: &Context,
    user: Ptr<Operation>,
    reference: &CellRefAttr,
    symbol_tables: &mut SymbolTableCollection,
) -> Result<CellDefOp> {
    let loc = user.deref(ctx).loc();
    let library = symbol_tables
        .lookup_symbol_in_nearest_table(ctx, user, &reference.library)
        .and_then(|op| Operation::get_op::<LibraryOp>(op.get_operation(), ctx));
    let Some(library) = library else {
        return verify_err!(loc, "there is no netlist.library @{}", reference.library);
    };
    let table: Box<dyn SymbolTableInterface> = Box::new(library);
    let cell = symbol_tables
        .lookup_symbol_in_table(ctx, table, &reference.cell)
        .and_then(|op| Operation::get_op::<CellDefOp>(op.get_operation(), ctx));
    match cell {
        Some(cell) => Ok(cell),
        None => verify_err!(
            loc,
            "library @{} has no cell @{}",
            reference.library,
            reference.cell
        ),
    }
}
