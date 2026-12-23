//! Cell libraries: `netlist.library`, `netlist.cell_def` and
//! `netlist.yield`.

use std::collections::HashSet;

use pliron::{
    arg_err,
    basic_block::BasicBlock,
    builtin::{
        attributes::{BoolAttr, FPDoubleAttr, StringAttr, VecAttr},
        op_interfaces::{
            IsTerminatorInterface, IsolatedFromAboveInterface, NOpdsInterface, NRegionsInterface,
            NResultsInterface, NoTerminatorInterface, OneRegionInterface,
            SingleBlockRegionInterface, SymbolOpInterface, SymbolTableInterface,
        },
    },
    common_traits::Verify,
    context::{Context, Ptr},
    derive::pliron_op,
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use super::attributes::{AsyncPin, CellClass, FlopAttr, Pin, PinDirection, PinKind, PinsAttr};
use crate::{
    attr_utils::required_attr,
    hw::{ConstantOp, cycles::check_comb_cycles},
    synth::AndInvOp,
};

/// The area of a cell. One without an area is not known to be small.
pub(super) fn area(ctx: &Context, def: &CellDefOp) -> f64 {
    def.get_attr_area(ctx)
        .map_or(f64::INFINITY, |a| f64::from(FPDoubleAttr::clone(&a)))
}

/// A library of cells. It is a symbol table, and holds only
/// `netlist.cell_def`.
///
/// The attributes say where the library comes from. `liberty_files` and
/// `lef_files` hold strings, and `default_corner` is the corner to use for
/// timing when none is named.
#[pliron_op(
    name = "netlist.library",
    format,
    interfaces = [
        OneRegionInterface,
        NRegionsInterface<1>,
        SingleBlockRegionInterface,
        NoTerminatorInterface,
        SymbolTableInterface,
        SymbolOpInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>,
    ],
    attributes = (
        liberty_files: VecAttr,
        lef_files: VecAttr,
        default_corner: StringAttr
    ),
)]
pub struct LibraryOp;

impl Verify for LibraryOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        for (name, files) in [
            ("liberty_files", self.get_attr_liberty_files(ctx)),
            ("lef_files", self.get_attr_lef_files(ctx)),
        ] {
            let strings =
                |f: &VecAttr| f.0.iter().all(|a| a.downcast_ref::<StringAttr>().is_some());
            if files.is_some_and(|f| !strings(&f)) {
                return verify_err!(
                    self.loc(ctx),
                    "netlist.library {} must hold only strings",
                    name
                );
            }
        }
        for op in self.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if !Operation::is_op::<CellDefOp>(op, ctx) {
                return verify_err!(
                    op.deref(ctx).loc(),
                    "netlist.library may hold only netlist.cell_def, found {}",
                    Operation::get_opid(op, ctx)
                );
            }
        }
        Ok(())
    }
}

impl LibraryOp {
    /// Create an empty library.
    pub fn new(ctx: &mut Context, name: Identifier) -> Self {
        let op = Operation::new(ctx, Self::get_concrete_op_info(), vec![], vec![], vec![], 1);
        let library = LibraryOp { op };
        library.set_symbol_name(ctx, name);
        let block = BasicBlock::new(ctx, None, vec![]);
        block.insert_at_front(library.get_region(ctx), ctx);
        library
    }

    /// Add a cell at the end.
    pub fn add(&self, ctx: &mut Context, cell: &CellDefOp) {
        self.append_operation(ctx, cell.get_operation(), 0);
    }

    /// The cells, in order.
    pub fn cells(&self, ctx: &Context) -> Vec<CellDefOp> {
        let block = self.get_body(ctx, 0);
        let ops = block.deref(ctx).iter(ctx);
        ops.filter_map(|op| Operation::get_op::<CellDefOp>(op, ctx))
            .collect()
    }

    /// The cell named `name`.
    pub fn cell(&self, ctx: &Context, name: &str) -> Option<CellDefOp> {
        let mut cells = self.cells(ctx).into_iter();
        cells.find(|c| c.get_symbol_name(ctx).as_ref() == name)
    }

    /// Tell the mapper not to choose the cell named `name`. The Liberty file
    /// need not say so itself: which cells to avoid is often part of the setup
    /// of a flow. A name that no cell has is an error, as it may be misspelt.
    pub fn mark_dont_use(&self, ctx: &Context, name: &str) -> Result<()> {
        let Some(cell) = self.cell(ctx, name) else {
            return arg_err!(
                self.loc(ctx),
                "library @{} has no cell '{}'",
                self.get_symbol_name(ctx),
                name
            );
        };
        cell.set_attr_dont_use(ctx, BoolAttr::new(true));
        Ok(())
    }
}

/// A cell of a library: its pins, its class and its function.
///
/// A cell whose class [has a function](CellClass::has_function) has a region
/// of `synth.and_inv` and `hw.constant` on single bits, which ends with
/// `netlist.yield`:
///
/// | Class | Arguments | Yields |
/// |---|---|---|
/// | combinational, tie | the inputs | the outputs |
/// | buffer | the input | that same value |
/// | flop | the inputs for data and scan, then the state | the next state |
///
/// All in the order of the pins, without supply pins. The other classes have
/// no region: what they do is not known here.
#[pliron_op(
    name = "netlist.cell_def",
    format,
    interfaces = [
        SingleBlockRegionInterface,
        SymbolOpInterface,
        IsolatedFromAboveInterface,
        NOpdsInterface<0>,
        NResultsInterface<0>,
    ],
    attributes = (
        pins: PinsAttr,
        class: CellClass,
        flop: FlopAttr,
        area: FPDoubleAttr,
        dont_use: BoolAttr
    ),
)]
pub struct CellDefOp;

impl Verify for CellDefOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let parent = self.get_operation().deref(ctx).get_parent_op(ctx);
        if parent.is_some_and(|p| !Operation::is_op::<LibraryOp>(p, ctx)) {
            return verify_err!(
                self.loc(ctx),
                "netlist.cell_def must be inside a netlist.library"
            );
        }
        let class = self.class(ctx)?;
        self.verify_pins(ctx, class)?;
        self.verify_flop(ctx, class)?;
        self.verify_function(ctx, class)
    }
}

impl CellDefOp {
    /// Create a cell. If its class has a function, the caller fills the block
    /// from [`function`](Self::function), and ends it with a [`YieldOp`].
    pub fn new(ctx: &mut Context, name: Identifier, class: CellClass, pins: Vec<Pin>) -> Self {
        let regions = usize::from(class.has_function());
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, vec![], vec![], vec![], regions);
        let cell = CellDefOp { op };
        cell.set_symbol_name(ctx, name);
        let arguments = function_arguments(ctx, class, &pins);
        cell.set_attr_class(ctx, class);
        cell.set_attr_pins(ctx, PinsAttr(pins));
        if class.has_function() {
            let block = BasicBlock::new(ctx, None, arguments);
            let region = op.deref(ctx).get_region(0);
            block.insert_at_front(region, ctx);
        }
        cell
    }

    /// The class of the cell.
    pub fn class(&self, ctx: &Context) -> Result<CellClass> {
        required_attr(self, ctx, self.get_attr_class(ctx), "class")
    }

    /// All the pins, in order.
    pub fn pins(&self, ctx: &Context) -> Result<Vec<Pin>> {
        required_attr(self, ctx, self.get_attr_pins(ctx), "pins").map(|p| p.0)
    }

    /// The pins that an instance has an operand for, in order.
    pub fn inputs(&self, ctx: &Context) -> Result<Vec<Pin>> {
        Ok(signals(&self.pins(ctx)?, PinDirection::Input))
    }

    /// The pins that an instance has a result for, in order.
    pub fn outputs(&self, ctx: &Context) -> Result<Vec<Pin>> {
        Ok(signals(&self.pins(ctx)?, PinDirection::Output))
    }

    /// How the state behaves, if this is a flop.
    pub fn flop(&self, ctx: &Context) -> Option<FlopAttr> {
        self.get_attr_flop(ctx).map(|f| f.clone())
    }

    /// Whether the mapper must not choose this cell.
    pub fn is_dont_use(&self, ctx: &Context) -> bool {
        self.get_attr_dont_use(ctx)
            .is_some_and(|d| bool::from(d.clone()))
    }

    /// The block that computes the outputs, or the next state of a flop.
    pub fn function(&self, ctx: &Context) -> Option<Ptr<BasicBlock>> {
        let op = self.get_operation().deref(ctx);
        let region = op.regions().next()?;
        region.deref(ctx).get_head()
    }

    /// The operands of the function's `netlist.yield`.
    pub fn yielded(&self, ctx: &Context) -> Vec<Value> {
        let end = self
            .function(ctx)
            .and_then(|block| block.deref(ctx).get_terminator(ctx));
        end.map(|op| op.deref(ctx).operands().collect())
            .unwrap_or_default()
    }

    fn verify_pins(&self, ctx: &Context, class: CellClass) -> Result<()> {
        let loc = self.loc(ctx);
        let pins = self.pins(ctx)?;
        let mut names = HashSet::new();
        for pin in &pins {
            let name = pin.name.as_ref();
            if name.is_empty() {
                return verify_err!(loc, "netlist.cell_def has a pin without a name");
            }
            if !names.insert(name) {
                return verify_err!(loc, "netlist.cell_def has two pins named '{}'", name);
            }
            let direction = pin.direction;
            if direction == PinDirection::Inout
                && !pin.kind.is_supply()
                && class != CellClass::Macro
            {
                return verify_err!(
                    loc,
                    "pin '{}' may be inout only if it is a supply or belongs to a macro",
                    name
                );
            }
            let only_input = matches!(pin.kind, PinKind::ScanIn | PinKind::ScanEnable);
            if only_input && direction != PinDirection::Input {
                return verify_err!(loc, "scan pin '{}' must be an input", name);
            }
        }

        let (inputs, outputs) = (self.inputs(ctx)?, self.outputs(ctx)?);
        let clocks = inputs.iter().filter(|p| p.kind == PinKind::Clock).count();
        let data = |pins: &[Pin]| pins.iter().all(|p| p.kind == PinKind::Data);
        let (valid, rule) = match class {
            CellClass::Combinational => (
                !inputs.is_empty() && !outputs.is_empty() && data(&inputs) && data(&outputs),
                "a combinational cell must have inputs and outputs, all for data",
            ),
            CellClass::Buffer => (
                matches!((inputs.as_slice(), outputs.as_slice()),
                    ([i], [o]) if i.kind == o.kind),
                "a buffer must have one input and one output of the same kind",
            ),
            CellClass::Tie => (
                inputs.is_empty() && !outputs.is_empty() && data(&outputs),
                "a tie cell must have only outputs, all for data",
            ),
            CellClass::Flop | CellClass::Latch => (
                clocks == 1 && !outputs.is_empty() && data(&outputs),
                "a flop or latch must have exactly one clock pin, and outputs for data",
            ),
            CellClass::ClockGate => (
                clocks == 1 && matches!(outputs.as_slice(), [o] if o.kind == PinKind::Clock),
                "a clock gate must have exactly one clock input, and one output, a clock",
            ),
            CellClass::Macro => (true, ""),
            CellClass::PhysicalOnly => (
                outputs.is_empty(),
                "a physical-only cell must have no output",
            ),
        };
        if !valid {
            return verify_err!(loc, "{}", rule);
        }
        Ok(())
    }

    /// The flop attribute describes exactly the asynchronous pins and the
    /// outputs.
    fn verify_flop(&self, ctx: &Context, class: CellClass) -> Result<()> {
        let loc = self.loc(ctx);
        let flop = match (class, self.flop(ctx)) {
            (CellClass::Flop, Some(flop)) => flop,
            (CellClass::Flop, None) => {
                return verify_err!(loc, "a flop requires attribute 'flop'");
            }
            (_, Some(_)) => return verify_err!(loc, "only a flop may have attribute 'flop'"),
            (_, None) => return Ok(()),
        };
        let inputs = self.inputs(ctx)?;
        for (kind, what, described) in [
            (PinKind::AsyncReset, "clear", &flop.clear),
            (PinKind::AsyncSet, "preset", &flop.preset),
        ] {
            let pins: Vec<&StringAttr> = inputs
                .iter()
                .filter(|p| p.kind == kind)
                .map(|p| &p.name)
                .collect();
            let described: Vec<&StringAttr> = described.iter().map(|a: &AsyncPin| &a.pin).collect();
            if pins != described {
                return verify_err!(
                    loc,
                    "the {} pin of attribute 'flop' must be the only pin of that kind",
                    what
                );
            }
        }
        let outputs = self.outputs(ctx)?.len();
        if flop.outputs.len() != outputs {
            return verify_err!(
                loc,
                "attribute 'flop' describes {} outputs, but the cell has {}",
                flop.outputs.len(),
                outputs
            );
        }
        Ok(())
    }

    fn verify_function(&self, ctx: &Context, class: CellClass) -> Result<()> {
        let loc = self.loc(ctx);
        let regions = self.get_operation().deref(ctx).num_regions();
        let expected = usize::from(class.has_function());
        if regions != expected {
            return verify_err!(
                loc,
                "a cell of class {} must have {} function region, found {}",
                class.disp(ctx),
                if expected == 0 { "no" } else { "one" },
                regions
            );
        }
        let Some(block) = self.function(ctx) else {
            return Ok(());
        };

        let arguments: Vec<TypeHandle> = block
            .deref(ctx)
            .arguments()
            .map(|a| a.get_type(ctx))
            .collect();
        if arguments != function_arguments(ctx, class, &self.pins(ctx)?) {
            return verify_err!(
                loc,
                "the arguments of the function must match the input pins{}",
                if class == CellClass::Flop {
                    ", and end with the state"
                } else {
                    ""
                }
            );
        }
        let end = block.deref(ctx).get_terminator(ctx);
        for op in block.deref(ctx).iter(ctx) {
            let allowed = Operation::is_op::<AndInvOp>(op, ctx)
                || Operation::is_op::<ConstantOp>(op, ctx)
                || (Some(op) == end && Operation::is_op::<YieldOp>(op, ctx));
            if !allowed {
                return verify_err!(
                    op.deref(ctx).loc(),
                    "{} is not allowed in the function of a cell",
                    Operation::get_opid(op, ctx)
                );
            }
        }
        check_comb_cycles(ctx, block)?;

        let yielded = self.yielded(ctx);
        let types: Vec<TypeHandle> = yielded.iter().map(|v| v.get_type(ctx)).collect();
        let expected: Vec<TypeHandle> = match class {
            CellClass::Flop => vec![PinKind::Data.net_type(ctx)],
            _ => {
                let outputs = self.outputs(ctx)?;
                outputs.iter().map(|p| p.kind.net_type(ctx)).collect()
            }
        };
        if types != expected {
            return verify_err!(
                loc,
                "the function must yield {}",
                if class == CellClass::Flop {
                    "the next state, one i1"
                } else {
                    "a value for each output pin"
                }
            );
        }
        if class == CellClass::Buffer && yielded != block.deref(ctx).arguments().collect::<Vec<_>>()
        {
            return verify_err!(loc, "the function of a buffer must yield its input");
        }
        let constant = |v: &Value| {
            v.defining_op()
                .is_some_and(|op| Operation::is_op::<ConstantOp>(op, ctx))
        };
        if class == CellClass::Tie && !yielded.iter().all(constant) {
            return verify_err!(loc, "the function of a tie cell must yield constants");
        }
        Ok(())
    }
}

/// The pins with this direction, without supplies.
fn signals(pins: &[Pin], direction: PinDirection) -> Vec<Pin> {
    let pins = pins.iter();
    pins.filter(|p| p.direction == direction && !p.kind.is_supply())
        .cloned()
        .collect()
}

/// The types of the arguments of the function of a cell.
fn function_arguments(ctx: &Context, class: CellClass, pins: &[Pin]) -> Vec<TypeHandle> {
    let kinds = signals(pins, PinDirection::Input)
        .into_iter()
        .map(|p| p.kind);
    if class != CellClass::Flop {
        return kinds.map(|k| k.net_type(ctx)).collect();
    }
    // The clock and the asynchronous pins act on the state directly.
    let sampled = |k: &PinKind| matches!(k, PinKind::Data | PinKind::ScanIn | PinKind::ScanEnable);
    kinds
        .filter(sampled)
        .chain([PinKind::Data])
        .map(|k| k.net_type(ctx))
        .collect()
}

/// The end of the function of a cell: its outputs, or the next state.
#[pliron_op(
    name = "netlist.yield",
    format,
    interfaces = [IsTerminatorInterface, NRegionsInterface<0>, NResultsInterface<0>],
)]
pub struct YieldOp;

impl Verify for YieldOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let parent = op.get_parent_op(ctx);
        if !parent.is_some_and(|p| Operation::is_op::<CellDefOp>(p, ctx)) {
            return verify_err!(op.loc(), "netlist.yield must be inside a netlist.cell_def");
        }
        Ok(())
    }
}

impl YieldOp {
    pub fn new(ctx: &mut Context, values: Vec<Value>) -> Self {
        let info = Self::get_concrete_op_info();
        let op = Operation::new(ctx, info, vec![], values, vec![], 0);
        YieldOp { op }
    }
}
