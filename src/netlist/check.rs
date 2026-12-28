//! Checks of a whole module against the libraries it uses
//! (`docs/netlist_dialect.md`, "Canonical forms").

use std::collections::{HashMap, HashSet};

use pliron::{
    basic_block::BasicBlock,
    builtin::op_interfaces::SymbolOpInterface,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::{Op, verify_op},
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::{TypeHandle, Typed},
    verify_err,
};

use super::{
    attributes::{CellClass, CellRefAttr, PinKind},
    cell::CellOp,
    library::{CellDefOp, LibraryOp},
    tie::TieOp,
};
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::{ConstantOp, InstanceOp, ModuleOp, OutputOp, cycles::check_comb_cycles_with},
    seq::{ClockGateOp, CompRegOp, FirRegOp, FromResetOp, ToResetOp},
    state_boundary::breaks_path,
    synth::{
        AndInvOp,
        forms::{check_bit_blasted, is_allowed_type},
    },
};

/// How far a module has been mapped to cells.
///
/// A net on a cell is a single bit. A word is only a bundle of nets: in both
/// forms it may be at a port of the module or of an instance, where
/// `comb.extract` takes a bit out of it and `comb.concat` puts it together, as in
/// [`Form::BitBlasted`](crate::synth::Form::BitBlasted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetlistForm {
    /// Cells, next to `synth.and_inv`, constants and registers that are not
    /// mapped yet. Only for use between mapping passes.
    Partial,
    /// Only cells, ties that have a cell, and instances of other modules, next
    /// to `seq.from_reset` and `seq.to_reset`, which only name a net again. No
    /// cell is one that the library says not to use. This is what place and
    /// route takes.
    Mapped,
}

/// Fail unless `module` is a valid netlist in `form` that uses only cells of
/// `libraries`.
///
/// On top of the verifiers of the ops, this checks:
/// - each cell exists, and its nets match its pins;
/// - the names of all instances in the module are different;
/// - no combinational cycle passes through the cells. A path goes through
///   combinational cells, buffers and clock gates, and from an asynchronous pin
///   of a flop to its outputs. It is not followed through latches and macros,
///   whose paths are not known here.
pub fn check_netlist(
    ctx: &Context,
    module: &ModuleOp,
    libraries: &[LibraryOp],
    form: NetlistForm,
) -> Result<()> {
    verify_op(module, ctx)?;
    let mut definitions: HashMap<CellRefAttr, CellDefOp> = HashMap::new();
    let mut names = HashSet::new();
    for library in libraries {
        verify_op(library, ctx)?;
        let name = library.get_symbol_name(ctx);
        if !names.insert(name.clone()) {
            return verify_err!(library.loc(ctx), "there are two libraries named @{}", name);
        }
        for cell in library.cells(ctx) {
            let reference = CellRefAttr {
                library: name.clone(),
                cell: cell.get_symbol_name(ctx),
            };
            definitions.insert(reference, cell);
        }
    }
    Checker {
        ctx,
        definitions,
        form,
    }
    .module(module.get_body(ctx))
}

/// Whether `module` is fully mapped to cells of `libraries`:
/// [`check_netlist`] with [`NetlistForm::Mapped`].
pub fn is_fully_mapped(ctx: &Context, module: &ModuleOp, libraries: &[LibraryOp]) -> bool {
    check_netlist(ctx, module, libraries, NetlistForm::Mapped).is_ok()
}

/// Whether `op` is logic, a register or a clock gate that no cell implements yet.
pub(super) fn is_unmapped_logic(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<AndInvOp>(op, ctx)
        || Operation::is_op::<CompRegOp>(op, ctx)
        || Operation::is_op::<FirRegOp>(op, ctx)
        || Operation::is_op::<ClockGateOp>(op, ctx)
}

struct Checker<'a> {
    ctx: &'a Context,
    definitions: HashMap<CellRefAttr, CellDefOp>,
    form: NetlistForm,
}

impl Checker<'_> {
    fn module(&self, body: Ptr<BasicBlock>) -> Result<()> {
        let ctx = self.ctx;
        for arg in body.deref(ctx).arguments() {
            self.net(arg.get_type(ctx), body.deref(ctx).loc())?;
        }
        let mut instances = HashSet::new();
        for op in body.deref(ctx).iter(ctx) {
            let loc = op.deref(ctx).loc();
            for result in op.deref(ctx).results() {
                self.net(result.get_type(ctx), loc.clone())?;
            }
            if let Some(name) = self.op(body, op)?
                && !instances.insert(name.clone())
            {
                return verify_err!(loc, "there are two instances named '{}'", name);
            }
        }
        check_comb_cycles_with(ctx, body, &|op, index| self.breaks_path(op, index))
    }

    fn net(&self, ty: TypeHandle, loc: Location) -> Result<()> {
        if is_allowed_type(self.ctx, ty) {
            return Ok(());
        }
        verify_err!(
            loc,
            "a net of a netlist must be a bit, a word, a clock or a reset, found {}",
            ty.disp(self.ctx)
        )
    }

    fn definition(&self, reference: &CellRefAttr, loc: Location) -> Result<&CellDefOp> {
        let Some(def) = self.definitions.get(reference) else {
            return verify_err!(
                loc,
                "there is no cell {} in the libraries",
                reference.disp(self.ctx)
            );
        };
        if self.form == NetlistForm::Mapped && def.is_dont_use(self.ctx) {
            return verify_err!(
                loc,
                "the library says not to use cell {}",
                reference.disp(self.ctx)
            );
        }
        Ok(def)
    }

    /// Check one op. Returns the name of the instance that it makes.
    fn op(&self, body: Ptr<BasicBlock>, op: Ptr<Operation>) -> Result<Option<String>> {
        let ctx = self.ctx;
        let loc = op.deref(ctx).loc();
        if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
            let def = self.definition(&cell.cell(ctx)?, loc)?;
            cell.verify_against(ctx, def)?;
            return cell.instance(ctx).map(Some);
        }
        if let Some(tie) = Operation::get_op::<TieOp>(op, ctx) {
            if let Some(reference) = tie.cell(ctx) {
                tie.verify_against(ctx, self.definition(&reference, loc)?)?;
            } else if self.form == NetlistForm::Mapped {
                return verify_err!(loc, "netlist.tie has no cell in a fully mapped netlist");
            }
            return Ok(tie.instance(ctx));
        }
        if let Some(instance) = Operation::get_op::<InstanceOp>(op, ctx) {
            return Ok(Some(instance.instance_name(ctx)?.into()));
        }
        check_bit_blasted(ctx, body, op)?;
        let unmapped = is_unmapped_logic(ctx, op) || Operation::is_op::<ConstantOp>(op, ctx);
        let allowed = Operation::is_op::<OutputOp>(op, ctx)
            || Operation::is_op::<ConcatOp>(op, ctx)
            || Operation::is_op::<ExtractOp>(op, ctx)
            || Operation::is_op::<FromResetOp>(op, ctx)
            || Operation::is_op::<ToResetOp>(op, ctx)
            || (unmapped && self.form == NetlistForm::Partial);
        if !allowed {
            return verify_err!(
                loc,
                "{} is not allowed in a {} netlist",
                Operation::get_opid(op, ctx),
                match self.form {
                    NetlistForm::Partial => "partially mapped",
                    NetlistForm::Mapped => "fully mapped",
                }
            );
        }
        Ok(None)
    }

    /// Whether no path goes from operand `index` of `op` to its results.
    fn breaks_path(&self, op: Ptr<Operation>, index: usize) -> bool {
        let ctx = self.ctx;
        let Some(cell) = Operation::get_op::<CellOp>(op, ctx) else {
            return breaks_path(ctx, op, index);
        };
        // The definition was found before, so nothing here fails.
        let def = cell.cell(ctx).ok().and_then(|c| self.definitions.get(&c));
        let class = def.and_then(|d| d.class(ctx).ok());
        match (def, class) {
            (Some(def), Some(CellClass::Flop)) => {
                let pins = def.inputs(ctx).unwrap_or_default();
                let kind = pins.get(index).map(|p| p.kind);
                !matches!(kind, Some(PinKind::AsyncReset | PinKind::AsyncSet))
            }
            (_, class) => matches!(class, Some(CellClass::Latch | CellClass::Macro)),
        }
    }
}
