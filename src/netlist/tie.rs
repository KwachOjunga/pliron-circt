//! `netlist.tie`: a net with a constant value.

use pliron::{
    builtin::{
        attributes::{BoolAttr, StringAttr},
        op_interfaces::{
            NOpdsInterface, NRegionsInterface, OneResultInterface, SymbolUserOpInterface,
        },
    },
    common_traits::Verify,
    context::Context,
    derive::{op_interface_impl, pliron_op},
    identifier::Identifier,
    op::Op,
    operation::Operation,
    result::Result,
    symbol_table::SymbolTableCollection,
    r#type::Typed,
    value::Value,
    verify_err,
};

use super::{
    attributes::{CellClass, CellRefAttr, PinKind},
    cell::resolve,
    library::CellDefOp,
};
use crate::{attr_utils::required_attr, comb::eval::get_constant_value};

/// A net that is always 0 or always 1.
///
/// Before mapping it stands for the constant alone. Once mapped it also has a
/// `tie_cell`, of class tie, and the `tie_instance` that this creates. The net is on
/// the first output pin of the cell that has the value. A cell with an output
/// for each value may have one of them open.
#[pliron_op(
    name = "netlist.tie",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<0>, OneResultInterface],
    attributes = (tie_value: BoolAttr, tie_cell: CellRefAttr, tie_instance: StringAttr),
)]
pub struct TieOp;

impl Verify for TieOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        self.value(ctx)?;
        if self.result(ctx).get_type(ctx) != PinKind::Data.net_type(ctx) {
            return verify_err!(self.loc(ctx), "netlist.tie must have type i1");
        }
        match (self.cell(ctx), self.instance(ctx)) {
            (None, None) => Ok(()),
            (Some(_), Some(name)) if !name.is_empty() => Ok(()),
            _ => verify_err!(
                self.loc(ctx),
                "netlist.tie must have both a cell and the name of its instance, or neither"
            ),
        }
    }
}

#[op_interface_impl]
impl SymbolUserOpInterface for TieOp {
    fn verify_symbol_uses(
        &self,
        ctx: &Context,
        symbol_tables: &mut SymbolTableCollection,
    ) -> Result<()> {
        let Some(cell) = self.cell(ctx) else {
            return Ok(());
        };
        let def = resolve(ctx, self.get_operation(), &cell, symbol_tables)?;
        self.verify_against(ctx, &def)
    }

    fn used_symbols(&self, ctx: &Context) -> Vec<Identifier> {
        self.cell(ctx).map(|c| c.library).into_iter().collect()
    }
}

impl TieOp {
    /// Create a constant that no cell implements yet.
    pub fn new(ctx: &mut Context, value: bool) -> Self {
        let net = PinKind::Data.net_type(ctx);
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, vec![net], vec![], vec![], 0);
        let tie = TieOp { op };
        tie.set_attr_tie_value(ctx, BoolAttr::new(value));
        tie
    }

    /// Implement the constant with an instance of `cell`.
    pub fn map(&self, ctx: &Context, cell: CellRefAttr, instance: &str) {
        self.set_attr_tie_cell(ctx, cell);
        self.set_attr_tie_instance(ctx, instance.to_string().into());
    }

    /// The value of the net.
    pub fn value(&self, ctx: &Context) -> Result<bool> {
        required_attr(self, ctx, self.get_attr_tie_value(ctx), "tie_value").map(bool::from)
    }

    /// The cell that implements the constant.
    pub fn cell(&self, ctx: &Context) -> Option<CellRefAttr> {
        self.get_attr_tie_cell(ctx).map(|c| c.clone())
    }

    /// The name of the instance of that cell.
    pub fn instance(&self, ctx: &Context) -> Option<String> {
        self.get_attr_tie_instance(ctx)
            .map(|i| String::from(i.clone()))
    }

    /// The net.
    pub fn result(&self, ctx: &Context) -> Value {
        self.get_operation().deref(ctx).get_result(0)
    }

    /// The name of the pin of `def` that drives the net, if there is one.
    pub fn pin(&self, ctx: &Context, def: &CellDefOp) -> Result<Option<String>> {
        Self::output_with(ctx, def, self.value(ctx)?)
    }

    /// The name of the first output of `def` that is always `value`.
    pub(super) fn output_with(
        ctx: &Context,
        def: &CellDefOp,
        value: bool,
    ) -> Result<Option<String>> {
        let outputs = def.outputs(ctx)?.into_iter().zip(def.yielded(ctx));
        let mut same = outputs
            .filter(|(_, v)| get_constant_value(ctx, *v).is_some_and(|c| c.is_zero() != value));
        Ok(same.next().map(|(pin, _)| pin.name.into()))
    }

    /// Fail unless `def` can implement the constant.
    pub(super) fn verify_against(&self, ctx: &Context, def: &CellDefOp) -> Result<()> {
        if def.class(ctx)? != CellClass::Tie || self.pin(ctx, def)?.is_none() {
            return verify_err!(
                self.loc(ctx),
                "netlist.tie needs a tie cell with an output that is {}",
                u8::from(self.value(ctx)?)
            );
        }
        Ok(())
    }
}
