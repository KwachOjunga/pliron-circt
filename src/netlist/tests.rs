//! Tests of the `netlist` dialect: every verifier rule, and every rule of the
//! check of a whole module.

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::{BoolAttr, FPDoubleAttr, StringAttr, VecAttr},
        op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface, SymbolUserOpInterface},
        ops::ModuleOp as DesignOp,
    },
    combine::Parser,
    context::{Context, Ptr},
    identifier::Identifier,
    irfmt::parsers::spaced,
    linked_list::ContainsLinkedList,
    location::Source,
    op::{Op, verify_op},
    operation::Operation,
    parsable::{State, state_stream_from_iterator},
    printable::Printable,
    value::Value,
};

use super::*;
use crate::{
    comb::{AddOp, ConcatOp, ExtractOp},
    hw::{InstanceOp, ModuleOp, OutputOp},
    seq::{ClockType, CompRegOp, ResetType},
    synth::{AndInvOp, builder::index_attr},
    test_support::{arg, constant, context, int_ty, module},
};

fn id(name: &str) -> Identifier {
    name.try_into().unwrap()
}

fn append(ctx: &Context, body: Ptr<BasicBlock>, op: &impl Op) {
    op.get_operation().insert_at_back(body, ctx);
}

/// The error of verifying `op`.
fn error(ctx: &Context, op: &impl Op) -> String {
    verify_op(op, ctx).unwrap_err().disp(ctx).to_string()
}

fn assert_contains(text: &str, part: &str) {
    assert!(text.contains(part), "expected '{part}' in: {text}");
}

fn nand(ctx: &mut Context, body: Ptr<BasicBlock>, a: Value, b: Value) -> Value {
    let i1 = int_ty(ctx, 1);
    let and = AndInvOp::new(ctx, &[(a, false), (b, false)], i1);
    append(ctx, body, &and);
    let and = and.result(ctx);
    let not = AndInvOp::new(ctx, &[(and, true)], i1);
    append(ctx, body, &not);
    not.result(ctx)
}

fn end(ctx: &mut Context, body: Ptr<BasicBlock>, values: &[Value]) {
    let end = YieldOp::new(ctx, values.to_vec());
    append(ctx, body, &end);
}

/// A cell whose function yields the arguments at these positions.
fn wired(
    ctx: &mut Context,
    name: &str,
    class: CellClass,
    pins: Vec<Pin>,
    yields: &[usize],
) -> CellDefOp {
    let cell = CellDefOp::new(ctx, id(name), class, pins);
    if let Some(body) = cell.function(ctx) {
        let values: Vec<Value> = yields.iter().map(|i| arg(ctx, body, *i)).collect();
        end(ctx, body, &values);
    }
    cell
}

fn supplies() -> [Pin; 2] {
    [
        Pin::new("VPWR", PinDirection::Inout, PinKind::Power),
        Pin::new("VGND", PinDirection::Inout, PinKind::Ground),
    ]
}

fn clock_in(name: &str) -> Pin {
    Pin::new(name, PinDirection::Input, PinKind::Clock)
}

fn clock_out(name: &str) -> Pin {
    Pin::new(name, PinDirection::Output, PinKind::Clock)
}

fn nand2(ctx: &mut Context, name: &str) -> CellDefOp {
    let mut pins = vec![Pin::input("A"), Pin::input("B"), Pin::output("Y")];
    pins.extend(supplies());
    let cell = CellDefOp::new(ctx, id(name), CellClass::Combinational, pins);
    let body = cell.function(ctx).unwrap();
    let (a, b) = (arg(ctx, body, 0), arg(ctx, body, 1));
    let y = nand(ctx, body, a, b);
    end(ctx, body, &[y]);
    cell.set_attr_area(ctx, FPDoubleAttr::from(3.7536));
    cell
}

/// A tie cell with an output that is 1 and one that is 0.
fn conb(ctx: &mut Context) -> CellDefOp {
    let pins = vec![Pin::output("HI"), Pin::output("LO")];
    let cell = CellDefOp::new(ctx, id("conb"), CellClass::Tie, pins);
    let body = cell.function(ctx).unwrap();
    let values = [constant(ctx, body, 1, 1), constant(ctx, body, 1, 0)];
    end(ctx, body, &values);
    cell
}

fn flop_pins() -> Vec<Pin> {
    vec![
        clock_in("CLK"),
        Pin::input("D"),
        Pin::new("RESET_B", PinDirection::Input, PinKind::AsyncReset),
        Pin::output("Q"),
        Pin::output("QN"),
    ]
}

fn flop_attr() -> FlopAttr {
    FlopAttr {
        edge: ClockEdge::Rising,
        clear: Some(AsyncPin {
            pin: "RESET_B".to_string().into(),
            active: ActiveLevel::Low,
        }),
        preset: None,
        outputs: vec![FlopOutput::State, FlopOutput::Inverse],
    }
}

/// A flop with a reset, whose next state is `D`.
fn flop(ctx: &mut Context) -> CellDefOp {
    let cell = wired(ctx, "dfrbp", CellClass::Flop, flop_pins(), &[0]);
    cell.set_attr_flop(ctx, flop_attr());
    cell
}

/// One cell of each class.
fn library(ctx: &mut Context) -> LibraryOp {
    let library = LibraryOp::new(ctx, id("lib"));
    let gate_pins = vec![clock_in("CLK"), Pin::input("GATE"), clock_out("GCLK")];
    let latch_pins = vec![clock_in("GATE"), Pin::input("D"), Pin::output("Q")];
    let ram_pins = vec![clock_in("CK"), Pin::input("A"), Pin::output("Q")];
    let pad_pins = vec![Pin::new("PAD", PinDirection::Inout, PinKind::Data)];
    let bad = nand2(ctx, "bad_nand2");
    bad.set_attr_dont_use(ctx, BoolAttr::new(true));
    let bad_tie = conb(ctx);
    bad_tie.set_symbol_name(ctx, id("bad_conb"));
    bad_tie.set_attr_dont_use(ctx, BoolAttr::new(true));
    let clkbuf = vec![clock_in("A"), clock_out("X")];
    let buf = vec![Pin::input("A"), Pin::output("X")];
    let cells = [
        nand2(ctx, "nand2"),
        bad,
        conb(ctx),
        bad_tie,
        flop(ctx),
        wired(ctx, "buf", CellClass::Buffer, buf, &[0]),
        wired(ctx, "clkbuf", CellClass::Buffer, clkbuf, &[0]),
        wired(ctx, "dlclkp", CellClass::ClockGate, gate_pins, &[]),
        wired(ctx, "dlxtp", CellClass::Latch, latch_pins, &[]),
        wired(ctx, "ram", CellClass::Macro, ram_pins, &[]),
        wired(ctx, "pad", CellClass::Macro, pad_pins, &[]),
        wired(ctx, "fill", CellClass::PhysicalOnly, supplies().into(), &[]),
    ];
    for cell in &cells {
        library.add(ctx, cell);
    }
    library
}

/// A module under construction, with the library of its cells.
struct Net {
    ctx: Context,
    library: LibraryOp,
    module: ModuleOp,
    body: Ptr<BasicBlock>,
}

impl Net {
    /// The inputs are: two `i1`, a clock and a reset.
    fn new() -> Self {
        let mut ctx = context();
        let library = library(&mut ctx);
        let (i1, clock) = (int_ty(&ctx, 1), ClockType::get(&ctx).into());
        let reset = ResetType::get(&ctx).into();
        let (module, body) = module(&mut ctx, "top", vec![i1, i1, clock, reset]);
        Net {
            ctx,
            library,
            module,
            body,
        }
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.body, index)
    }

    fn def(&self, name: &str) -> CellDefOp {
        let cells = self.library.cells(&self.ctx).into_iter();
        let mut named = cells.filter(|c| c.get_symbol_name(&self.ctx) == id(name));
        named.next().unwrap()
    }

    fn cell(&mut self, def: &str, instance: &str, inputs: &[Value]) -> CellOp {
        let def = self.def(def);
        let inputs = inputs.to_vec();
        let cell = CellOp::new(&mut self.ctx, &self.library, &def, instance, inputs).unwrap();
        append(&self.ctx, self.body, &cell);
        cell
    }

    fn tie(&mut self, value: bool, cell: Option<&str>) -> TieOp {
        let tie = TieOp::new(&mut self.ctx, value);
        if let Some(cell) = cell {
            tie.map(&self.ctx, reference("lib", cell), "tie");
        }
        append(&self.ctx, self.body, &tie);
        tie
    }

    fn finish(&mut self, outputs: &[Value]) {
        let out = OutputOp::new(&mut self.ctx, outputs.to_vec());
        append(&self.ctx, self.body, &out);
        self.module.declare_numbered_outputs(&self.ctx).unwrap();
    }

    fn check(&self, form: NetlistForm) -> Result<(), String> {
        check_netlist(&self.ctx, &self.module, &[self.library], form)
            .map_err(|e| e.disp(&self.ctx).to_string())
    }

    /// The module is wrong in both forms, for this reason.
    fn assert_invalid(&self, reason: &str) {
        for form in [NetlistForm::Partial, NetlistForm::Mapped] {
            assert_contains(&self.check(form).unwrap_err(), reason);
        }
    }

    /// The module is valid while it is mapped, but not after, for this reason.
    fn assert_only_partial(&self, reason: &str) {
        self.check(NetlistForm::Partial).unwrap();
        assert_contains(&self.check(NetlistForm::Mapped).unwrap_err(), reason);
        assert!(!is_fully_mapped(&self.ctx, &self.module, &[self.library]));
    }

    /// Put the library and the module in one design, where symbols resolve.
    fn design(&mut self) -> DesignOp {
        let design = DesignOp::new(&mut self.ctx, id("design"));
        design.append_operation(&mut self.ctx, self.library.get_operation(), 0);
        design.append_operation(&mut self.ctx, self.module.get_operation(), 0);
        design
    }
}

fn reference(library: &str, cell: &str) -> CellRefAttr {
    CellRefAttr {
        library: id(library),
        cell: id(cell),
    }
}

/// A module that uses a cell of each class that has pins for signals.
fn mapped() -> Net {
    let mut n = Net::new();
    let (a, b, clock, reset) = (n.arg(0), n.arg(1), n.arg(2), n.arg(3));
    let clock = n.cell("clkbuf", "u_clkbuf", &[clock]).results(&n.ctx)[0];
    let gated = n.cell("dlclkp", "u_gate", &[clock, b]).results(&n.ctx)[0];
    let y = n.cell("nand2", "u_nand", &[a, b]).results(&n.ctx)[0];
    let q = n.cell("dfrbp", "u_reg", &[gated, y, reset]).results(&n.ctx)[1];
    let latched = n.cell("dlxtp", "u_latch", &[clock, q]).results(&n.ctx)[0];
    let read = n.cell("ram", "u_ram", &[clock, latched]).results(&n.ctx)[0];
    let x = n.cell("buf", "u_buf", &[read]).results(&n.ctx)[0];
    n.cell("fill", "u_fill", &[]);
    let tie = n.tie(true, Some("conb"));
    let one = tie.result(&n.ctx);
    n.finish(&[x, one]);
    n
}

// ---------------------------------------------------------------------------
// Libraries
// ---------------------------------------------------------------------------

#[test]
fn a_library_with_every_class_verifies() {
    let mut ctx = context();
    let library = library(&mut ctx);
    let files = |name: &str| VecAttr::new(vec![Box::new(StringAttr::new(name.to_string()))]);
    library.set_attr_liberty_files(&ctx, files("tt.lib"));
    library.set_attr_lef_files(&ctx, files("cells.lef"));
    library.set_attr_default_corner(&ctx, "tt".to_string().into());
    verify_op(&library, &ctx).unwrap();
    assert_eq!(library.cells(&ctx).len(), 12);
}

#[test]
fn library_files_must_be_strings() {
    let mut ctx = context();
    let library = LibraryOp::new(&mut ctx, id("lib"));
    let wrong = || VecAttr::new(vec![Box::new(BoolAttr::new(true))]);
    library.set_attr_lef_files(&ctx, wrong());
    assert_contains(&error(&ctx, &library), "lef_files must hold only strings");
    library.set_attr_liberty_files(&ctx, wrong());
    assert_contains(
        &error(&ctx, &library),
        "liberty_files must hold only strings",
    );
}

#[test]
fn a_library_holds_only_cells() {
    let mut ctx = context();
    let library = LibraryOp::new(&mut ctx, id("lib"));
    let body = library.get_body(&ctx, 0);
    constant(&mut ctx, body, 1, 0);
    assert_contains(&error(&ctx, &library), "may hold only netlist.cell_def");
}

#[test]
fn cell_names_are_unique_in_a_library() {
    let mut ctx = context();
    let library = LibraryOp::new(&mut ctx, id("lib"));
    for _ in 0..2 {
        let cell = nand2(&mut ctx, "nand2");
        library.add(&mut ctx, &cell);
    }
    assert_contains(&error(&ctx, &library), "Symbol nand2");
}

/// Looking a cell up in a library with a name twice would panic, so the library
/// must be rejected before that.
#[test]
fn a_library_in_use_with_a_name_twice_is_an_error() {
    let mut n = mapped();
    let again = nand2(&mut n.ctx, "nand2");
    n.library.add(&mut n.ctx, &again);
    n.assert_invalid("Symbol nand2");
    let design = n.design();
    assert_contains(&error(&n.ctx, &design), "Symbol nand2");
}

// ---------------------------------------------------------------------------
// Cell definitions
// ---------------------------------------------------------------------------

#[test]
fn a_cell_definition_belongs_in_a_library() {
    let mut ctx = context();
    let design = DesignOp::new(&mut ctx, id("design"));
    let cell = nand2(&mut ctx, "nand2");
    design.append_operation(&mut ctx, cell.get_operation(), 0);
    assert_contains(&error(&ctx, &design), "must be inside a netlist.library");
}

#[test]
fn class_and_pins_are_required() {
    let mut ctx = context();
    for attribute in ["class", "pins"] {
        let cell = nand2(&mut ctx, "nand2");
        let op = cell.get_operation();
        let mut op = op.deref_mut(&ctx);
        let before = op.attributes.0.len();
        op.attributes
            .0
            .retain(|key, _| !key.to_string().ends_with(attribute));
        assert_eq!(op.attributes.0.len() + 1, before);
        drop(op);
        assert_contains(&error(&ctx, &cell), attribute);
    }
}

#[test]
fn each_class_has_rules_for_its_pins() {
    use CellClass::*;
    let (a, b, y, z) = (
        || Pin::input("A"),
        || Pin::input("B"),
        || Pin::output("Y"),
        || Pin::output("Z"),
    );
    let inout = || Pin::new("P", PinDirection::Inout, PinKind::Data);
    let cases: Vec<(CellClass, Vec<Pin>, &str)> = vec![
        (
            Combinational,
            vec![Pin::input(""), y()],
            "a pin without a name",
        ),
        (Combinational, vec![a(), a(), y()], "two pins named 'A'"),
        (
            Combinational,
            vec![a(), inout(), y()],
            "pin 'P' may be inout only",
        ),
        (
            Combinational,
            vec![a(), Pin::new("SO", PinDirection::Output, PinKind::ScanIn)],
            "scan pin 'SO' must be an input",
        ),
        (
            Combinational,
            vec![
                a(),
                Pin::new("SO", PinDirection::Output, PinKind::ScanEnable),
            ],
            "scan pin 'SO' must be an input",
        ),
        (Combinational, vec![y()], "a combinational cell must have"),
        (Combinational, vec![a()], "a combinational cell must have"),
        (
            Combinational,
            vec![clock_in("C"), y()],
            "a combinational cell must have",
        ),
        (
            Combinational,
            vec![a(), clock_out("C")],
            "a combinational cell must have",
        ),
        (Buffer, vec![a(), b(), y()], "a buffer must have one input"),
        (Buffer, vec![a(), y(), z()], "a buffer must have one input"),
        (
            Buffer,
            vec![a(), clock_out("C")],
            "a buffer must have one input",
        ),
        (Tie, vec![a(), y()], "a tie cell must have only outputs"),
        (Tie, vec![], "a tie cell must have only outputs"),
        (
            Tie,
            vec![clock_out("C")],
            "a tie cell must have only outputs",
        ),
        (Flop, vec![a(), y()], "exactly one clock pin"),
        (
            Flop,
            vec![clock_in("C"), clock_in("D"), y()],
            "exactly one clock pin",
        ),
        (Flop, vec![clock_in("C"), a()], "exactly one clock pin"),
        (
            Flop,
            vec![clock_in("C"), a(), clock_out("Q")],
            "exactly one clock pin",
        ),
        (Latch, vec![a(), y()], "exactly one clock pin"),
        (
            ClockGate,
            vec![a(), clock_out("G")],
            "exactly one clock input",
        ),
        (
            ClockGate,
            vec![clock_in("C"), a(), y()],
            "exactly one clock input",
        ),
        (
            ClockGate,
            vec![clock_in("C"), a()],
            "exactly one clock input",
        ),
        (
            PhysicalOnly,
            vec![y()],
            "a physical-only cell must have no output",
        ),
    ];
    let mut ctx = context();
    for (class, pins, reason) in cases {
        let cell = wired(&mut ctx, "c", class, pins, &[]);
        assert_contains(&error(&ctx, &cell), reason);
    }
}

#[test]
fn a_flop_describes_its_state() {
    let mut ctx = context();
    let without = wired(&mut ctx, "c", CellClass::Flop, flop_pins(), &[0]);
    assert_contains(&error(&ctx, &without), "requires attribute 'flop'");

    let other = nand2(&mut ctx, "nand2");
    other.set_attr_flop(&ctx, flop_attr());
    assert_contains(
        &error(&ctx, &other),
        "only a flop may have attribute 'flop'",
    );

    let cell = flop(&mut ctx);
    verify_op(&cell, &ctx).unwrap();
    let good = flop_attr();
    let clear = |f: &FlopAttr| f.clear.clone();
    let undescribed = FlopAttr {
        clear: None,
        ..good.clone()
    };
    cell.set_attr_flop(&ctx, undescribed);
    assert_contains(&error(&ctx, &cell), "the clear pin");
    let mut wrong_pin = good.clone();
    wrong_pin.clear.as_mut().unwrap().pin = "D".to_string().into();
    cell.set_attr_flop(&ctx, wrong_pin);
    assert_contains(&error(&ctx, &cell), "the clear pin");
    let preset = FlopAttr {
        preset: clear(&good),
        ..good.clone()
    };
    cell.set_attr_flop(&ctx, preset);
    assert_contains(&error(&ctx, &cell), "the preset pin");
    let one_output = FlopAttr {
        outputs: vec![FlopOutput::State],
        ..good
    };
    cell.set_attr_flop(&ctx, one_output);
    assert_contains(
        &error(&ctx, &cell),
        "describes 1 outputs, but the cell has 2",
    );
}

#[test]
fn a_flop_with_scan_and_set_verifies() {
    let mut ctx = context();
    let pins = vec![
        clock_in("CLK_N"),
        Pin::input("D"),
        Pin::new("SCD", PinDirection::Input, PinKind::ScanIn),
        Pin::new("SCE", PinDirection::Input, PinKind::ScanEnable),
        Pin::new("SET_B", PinDirection::Input, PinKind::AsyncSet),
        Pin::output("Q"),
    ];
    let cell = wired(&mut ctx, "c", CellClass::Flop, pins, &[0]);
    cell.set_attr_flop(
        &ctx,
        FlopAttr {
            edge: ClockEdge::Falling,
            clear: None,
            preset: Some(AsyncPin {
                pin: "SET_B".to_string().into(),
                active: ActiveLevel::Low,
            }),
            outputs: vec![FlopOutput::State],
        },
    );
    verify_op(&cell, &ctx).unwrap();
    // D, SCD, SCE and the state.
    let body = cell.function(&ctx).unwrap();
    assert_eq!(body.deref(&ctx).get_num_arguments(), 4);
}

#[test]
fn only_some_classes_have_a_function() {
    let mut ctx = context();
    let pins = vec![clock_in("GATE"), Pin::input("D"), Pin::output("Q")];
    let latch = wired(&mut ctx, "c", CellClass::Latch, pins.clone(), &[]);
    latch.set_attr_class(&ctx, CellClass::Flop);
    latch.set_attr_flop(
        &ctx,
        FlopAttr {
            clear: None,
            outputs: vec![FlopOutput::State],
            ..flop_attr()
        },
    );
    assert_contains(
        &error(&ctx, &latch),
        "must have one function region, found 0",
    );

    let cell = wired(&mut ctx, "c", CellClass::Flop, pins, &[0]);
    cell.set_attr_class(&ctx, CellClass::Latch);
    assert_contains(&error(&ctx, &cell), "must have no function region, found 1");
}

#[test]
fn the_function_takes_the_input_pins() {
    let mut ctx = context();
    let cell = nand2(&mut ctx, "nand2");
    let pins = |names: &[&str]| {
        let inputs = names.iter().map(|n| Pin::input(n));
        PinsAttr(inputs.chain([Pin::output("Y")]).collect())
    };
    cell.set_attr_pins(&ctx, pins(&["A", "B", "C"]));
    let text = error(&ctx, &cell);
    assert_contains(&text, "arguments of the function must match the input pins");
    cell.set_attr_pins(&ctx, pins(&["A", "B"]));
    verify_op(&cell, &ctx).unwrap();

    // A flop also takes its state.
    let cell = flop(&mut ctx);
    let mut more = flop_pins();
    more.push(Pin::input("E"));
    cell.set_attr_pins(&ctx, PinsAttr(more));
    assert_contains(&error(&ctx, &cell), "and end with the state");
}

#[test]
fn the_function_is_combinational_logic() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let pins = || vec![Pin::input("A"), Pin::output("Y")];
    let new = |ctx: &mut Context| {
        let cell = CellDefOp::new(ctx, id("c"), CellClass::Combinational, pins());
        (cell, cell.function(ctx).unwrap())
    };

    let (cell, body) = new(&mut ctx);
    assert_contains(&error(&ctx, &cell), "missing a terminator");

    let a = arg(&ctx, body, 0);
    let add = AddOp::new(&mut ctx, vec![a, a], i1);
    append(&ctx, body, &add);
    end(&mut ctx, body, &[a]);
    assert_contains(
        &error(&ctx, &cell),
        "comb.add is not allowed in the function",
    );

    let (cell, body) = new(&mut ctx);
    let a = arg(&ctx, body, 0);
    let node = AndInvOp::new(&mut ctx, &[(a, false), (a, true)], i1);
    append(&ctx, body, &node);
    let y = node.result(&ctx);
    Operation::replace_operand(node.get_operation(), &ctx, 0, y);
    end(&mut ctx, body, &[y]);
    assert!(verify_op(&cell, &ctx).is_err(), "a cycle must be rejected");
}

#[test]
fn the_function_yields_the_outputs() {
    let mut ctx = context();
    let pins = || vec![Pin::input("A"), Pin::output("Y")];
    let two = wired(&mut ctx, "c", CellClass::Combinational, pins(), &[0, 0]);
    assert_contains(&error(&ctx, &two), "must yield a value for each output pin");

    let cell = CellDefOp::new(&mut ctx, id("c"), CellClass::Combinational, pins());
    let body = cell.function(&ctx).unwrap();
    let wide = constant(&mut ctx, body, 2, 0);
    end(&mut ctx, body, &[wide]);
    assert_contains(
        &error(&ctx, &cell),
        "must yield a value for each output pin",
    );

    let cell = wired(&mut ctx, "c", CellClass::Flop, flop_pins(), &[0, 1]);
    cell.set_attr_flop(&ctx, flop_attr());
    assert_contains(&error(&ctx, &cell), "must yield the next state, one i1");
}

#[test]
fn buffers_and_ties_have_fixed_functions() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let pins = vec![Pin::input("A"), Pin::output("X")];
    let inverter = CellDefOp::new(&mut ctx, id("inv"), CellClass::Buffer, pins);
    let body = inverter.function(&ctx).unwrap();
    let a = arg(&ctx, body, 0);
    let not = AndInvOp::new(&mut ctx, &[(a, true)], i1);
    append(&ctx, body, &not);
    let y = not.result(&ctx);
    end(&mut ctx, body, &[y]);
    assert_contains(&error(&ctx, &inverter), "a buffer must yield its input");

    let tie = CellDefOp::new(&mut ctx, id("t"), CellClass::Tie, vec![Pin::output("X")]);
    let body = tie.function(&ctx).unwrap();
    let zero = constant(&mut ctx, body, 1, 0);
    let not = AndInvOp::new(&mut ctx, &[(zero, true)], i1);
    append(&ctx, body, &not);
    let y = not.result(&ctx);
    end(&mut ctx, body, &[y]);
    assert_contains(&error(&ctx, &tie), "a tie cell must yield constants");
}

#[test]
fn yield_belongs_in_a_cell_definition() {
    let mut n = Net::new();
    let a = n.arg(0);
    end(&mut n.ctx, n.body, &[a]);
    let last = n.body.deref(&n.ctx).iter(&n.ctx).last().unwrap();
    let last = Operation::get_op::<YieldOp>(last, &n.ctx).unwrap();
    assert_contains(&error(&n.ctx, &last), "must be inside a netlist.cell_def");
}

// ---------------------------------------------------------------------------
// Instances and ties
// ---------------------------------------------------------------------------

#[test]
fn a_mapped_module_verifies() {
    let mut n = mapped();
    n.check(NetlistForm::Partial).unwrap();
    n.check(NetlistForm::Mapped).unwrap();
    assert!(is_fully_mapped(&n.ctx, &n.module, &[n.library]));
    let design = n.design();
    verify_op(&design, &n.ctx).unwrap();
}

#[test]
fn an_instance_needs_a_cell_and_a_name() {
    let mut n = Net::new();
    let a = n.arg(0);
    let cell = n.cell("buf", "", &[a]);
    assert_contains(&error(&n.ctx, &cell), "instance must not be empty");
    cell.set_attr_instance(&n.ctx, "u".to_string().into());
    verify_op(&cell, &n.ctx).unwrap();
    assert!(!cell.is_dont_touch(&n.ctx));
    cell.set_attr_dont_touch(&n.ctx, BoolAttr::new(true));
    assert!(cell.is_dont_touch(&n.ctx));
    for attribute in ["instance", "cell"] {
        let op = cell.get_operation();
        op.deref_mut(&n.ctx)
            .attributes
            .0
            .retain(|key, _| !key.to_string().ends_with(attribute));
        assert_contains(&error(&n.ctx, &cell), attribute);
    }
}

/// A design in which `change` was made to a valid instance is rejected by the
/// symbol table as well as by the check of the module.
fn assert_bad_instance(def: &str, inputs: &[usize], change: impl Fn(&Net, &CellOp), why: &str) {
    let mut n = Net::new();
    let inputs: Vec<Value> = inputs.iter().map(|i| n.arg(*i)).collect();
    let cell = n.cell(def, "u", &inputs);
    change(&n, &cell);
    n.finish(&[]);
    n.assert_invalid(why);
    let design = n.design();
    assert_contains(&error(&n.ctx, &design), why);
}

#[test]
fn an_instance_matches_its_definition() {
    let none = |_: &Net, _: &CellOp| {};
    assert_bad_instance("nand2", &[0], none, "has 2 input pins (A, B)");
    assert_bad_instance(
        "clkbuf",
        &[0],
        none,
        "input pin 'A' of cell clkbuf needs a net of type",
    );
    assert_bad_instance("dfrbp", &[2, 0, 1], none, "input pin 'RESET_B'");
    assert_bad_instance("buf", &[2], none, "input pin 'A' of cell buf");
    assert_bad_instance("pad", &[], none, "its pin 'PAD' is inout");
    // The results are those of `buf`: one `i1`.
    let refer = |cell: &'static str| {
        move |n: &Net, c: &CellOp| c.set_attr_cell(&n.ctx, reference("lib", cell))
    };
    assert_bad_instance("buf", &[], refer("conb"), "has 2 output pins (HI, LO)");
    assert_bad_instance(
        "buf",
        &[2],
        refer("clkbuf"),
        "output pin 'X' of cell clkbuf",
    );
}

#[test]
fn an_instance_refers_to_an_existing_cell() {
    let mut n = Net::new();
    let a = n.arg(0);
    let cell = n.cell("buf", "u", &[a]);
    n.finish(&[]);
    assert_eq!(cell.used_symbols(&n.ctx), [id("lib")]);
    let design = n.design();
    verify_op(&design, &n.ctx).unwrap();
    for (library, name, why) in [
        ("lib", "nor9", "library @lib has no cell @nor9"),
        ("other", "buf", "there is no netlist.library @other"),
        // A symbol, but not of a library.
        ("top", "buf", "there is no netlist.library @top"),
    ] {
        cell.set_attr_cell(&n.ctx, reference(library, name));
        assert_contains(&error(&n.ctx, &design), why);
        n.assert_invalid("in the libraries");
    }
}

#[test]
fn a_tie_has_a_value_and_perhaps_a_cell() {
    let mut n = Net::new();
    let tie = n.tie(true, None);
    verify_op(&tie, &n.ctx).unwrap();
    assert!(tie.value(&n.ctx).unwrap());
    assert!(tie.used_symbols(&n.ctx).is_empty());

    tie.set_attr_tie_cell(&n.ctx, reference("lib", "conb"));
    assert_contains(&error(&n.ctx, &tie), "both a cell and the name");
    tie.set_attr_tie_instance(&n.ctx, String::new().into());
    assert_contains(&error(&n.ctx, &tie), "both a cell and the name");
    tie.set_attr_tie_instance(&n.ctx, "u".to_string().into());
    verify_op(&tie, &n.ctx).unwrap();
    assert_eq!(tie.used_symbols(&n.ctx), [id("lib")]);

    let op = tie.get_operation();
    op.deref_mut(&n.ctx)
        .attributes
        .0
        .retain(|key, _| !key.to_string().ends_with("value"));
    assert_contains(&error(&n.ctx, &tie), "value");

    let i2 = int_ty(&n.ctx, 2);
    let info = TieOp::get_concrete_op_info();
    let op = Operation::new(&mut n.ctx, info, vec![i2], vec![], vec![], 0);
    let wide = Operation::get_op::<TieOp>(op, &n.ctx).unwrap();
    wide.set_attr_tie_value(&n.ctx, BoolAttr::new(true));
    assert_contains(&error(&n.ctx, &wide), "must have type i1");
}

#[test]
fn a_tie_uses_the_pin_with_its_value() {
    let mut n = Net::new();
    let conb = n.def("conb");
    let (one, zero) = (n.tie(true, None), n.tie(false, None));
    assert_eq!(one.pin(&n.ctx, &conb).unwrap().unwrap(), "HI");
    assert_eq!(zero.pin(&n.ctx, &conb).unwrap().unwrap(), "LO");
}

#[test]
fn a_tie_needs_a_tie_cell_with_its_value() {
    let mut n = Net::new();
    let pins = vec![Pin::output("LO")];
    let low = CellDefOp::new(&mut n.ctx, id("tielo"), CellClass::Tie, pins);
    let body = low.function(&n.ctx).unwrap();
    let zero = constant(&mut n.ctx, body, 1, 0);
    end(&mut n.ctx, body, &[zero]);
    n.library.add(&mut n.ctx, &low);
    let tie = n.tie(true, Some("tielo"));
    n.finish(&[]);
    let design = n.design();
    let why = "needs a tie cell with an output that is 1";
    for cell in ["tielo", "nand2"] {
        tie.set_attr_tie_cell(&n.ctx, reference("lib", cell));
        n.assert_invalid(why);
        assert_contains(&error(&n.ctx, &design), why);
    }
    tie.set_attr_tie_value(&n.ctx, BoolAttr::new(false));
    tie.set_attr_tie_cell(&n.ctx, reference("lib", "tielo"));
    n.check(NetlistForm::Mapped).unwrap();
    verify_op(&design, &n.ctx).unwrap();
}

// ---------------------------------------------------------------------------
// Whole modules
// ---------------------------------------------------------------------------

#[test]
fn unmapped_logic_is_only_partial() {
    let mut n = Net::new();
    let (a, b) = (n.arg(0), n.arg(1));
    let y = nand(&mut n.ctx, n.body, a, b);
    let x = n.cell("buf", "u", &[y]).results(&n.ctx)[0];
    n.finish(&[x]);
    n.assert_only_partial("synth.and_inv is not allowed in a fully mapped netlist");

    let mut n = Net::new();
    let one = constant(&mut n.ctx, n.body, 1, 1);
    n.finish(&[one]);
    n.assert_only_partial("hw.constant is not allowed");

    let mut n = Net::new();
    let (d, clock, i1) = (n.arg(0), n.arg(2), int_ty(&n.ctx, 1));
    let reg = CompRegOp::new(&mut n.ctx, clock, d, i1);
    append(&n.ctx, n.body, &reg);
    n.finish(&[]);
    n.assert_only_partial("seq.compreg is not allowed");

    let mut n = Net::new();
    n.tie(true, None);
    n.finish(&[]);
    n.assert_only_partial("netlist.tie has no cell");
}

#[test]
fn cells_not_to_be_used_are_only_partial() {
    let mut n = Net::new();
    let (a, b) = (n.arg(0), n.arg(1));
    n.cell("bad_nand2", "u", &[a, b]);
    n.finish(&[]);
    n.assert_only_partial("says not to use cell");

    let mut n = Net::new();
    n.tie(true, Some("bad_conb"));
    n.finish(&[]);
    n.assert_only_partial("says not to use cell");
}

#[test]
fn other_ops_are_never_in_a_netlist() {
    let mut n = Net::new();
    let (a, i1) = (n.arg(0), int_ty(&n.ctx, 1));
    let add = AddOp::new(&mut n.ctx, vec![a, a], i1);
    append(&n.ctx, n.body, &add);
    n.finish(&[]);
    n.assert_invalid("comb.add is not allowed");
}

#[test]
fn words_are_only_where_registers_and_ports_need_them() {
    // A word port, whose bits a cell reads, and whose result is a word again.
    let word_port = || {
        let mut n = Net::new();
        let i2 = int_ty(&n.ctx, 2);
        (n.module, n.body) = module(&mut n.ctx, "wide", vec![i2]);
        n
    };
    let mut n = word_port();
    let (word, i1) = (n.arg(0), int_ty(&n.ctx, 1));
    let high = index_attr(&n.ctx, 1);
    let bit = ExtractOp::new(&mut n.ctx, word, high, i1);
    append(&n.ctx, n.body, &bit);
    let bit = bit.result(&n.ctx);
    let y = n.cell("buf", "u0", &[bit]).results(&n.ctx)[0];
    let i2 = int_ty(&n.ctx, 2);
    let concat = ConcatOp::new(&mut n.ctx, vec![y, bit], i2);
    append(&n.ctx, n.body, &concat);
    let out = concat.result(&n.ctx);
    n.finish(&[out]);
    n.assert_only_partial("a net of a netlist must be");

    // Logic on words is never a netlist.
    let mut n = word_port();
    let (word, i2) = (n.arg(0), int_ty(&n.ctx, 2));
    let not = AndInvOp::new(&mut n.ctx, &[(word, true)], i2);
    append(&n.ctx, n.body, &not);
    let out = not.result(&n.ctx);
    n.finish(&[out]);
    let error = n.check(NetlistForm::Partial).unwrap_err();
    assert_contains(&error, "synth.and_inv on i1");
}

#[test]
fn a_cell_can_be_marked_as_not_to_use() {
    let mut n = Net::new();
    let a = n.arg(0);
    let y = n.cell("buf", "u0", &[a]).results(&n.ctx)[0];
    n.finish(&[y]);
    n.check(NetlistForm::Mapped).unwrap();
    n.library.mark_dont_use(&n.ctx, "buf").unwrap();
    n.assert_only_partial("not to use cell");
    let error = n.library.mark_dont_use(&n.ctx, "bfu").unwrap_err();
    assert_contains(&error.disp(&n.ctx).to_string(), "has no cell 'bfu'");
}

#[test]
fn instance_names_are_unique_in_a_module() {
    // Cells, ties and instances of modules share the names.
    let cell = |n: &mut Net| {
        let a = n.arg(0);
        n.cell("buf", "tie", &[a]);
    };
    let tie = |n: &mut Net| {
        n.tie(true, Some("conb"));
    };
    let instance = |n: &mut Net| {
        let name = "tie".to_string().into();
        let op = InstanceOp::new(&mut n.ctx, name, id("child").into(), vec![], vec![]);
        append(&n.ctx, n.body, &op);
    };
    let makers: [&dyn Fn(&mut Net); 3] = [&cell, &tie, &instance];
    for (i, first) in makers.iter().enumerate() {
        for second in &makers[i..] {
            let mut n = Net::new();
            first(&mut n);
            n.finish(&[]);
            let end = n.body.deref(&n.ctx).get_terminator(&n.ctx).unwrap();
            end.unlink(&n.ctx);
            n.check_with_end(end).unwrap();
            end.unlink(&n.ctx);
            second(&mut n);
            let result = n.check_with_end(end);
            assert_contains(&result.unwrap_err(), "two instances named 'tie'");
        }
    }
}

impl Net {
    /// Put the unlinked terminator `end` back, and check the module.
    fn check_with_end(&self, end: Ptr<Operation>) -> Result<(), String> {
        end.insert_at_back(self.body, &self.ctx);
        self.check(NetlistForm::Mapped)
    }

    /// Make a cell that feeds itself through operand `index`.
    fn feedback(&mut self, def: &str, inputs: &[usize], index: usize) {
        let inputs: Vec<Value> = inputs.iter().map(|i| self.arg(*i)).collect();
        let cell = self.cell(def, "u", &inputs);
        let result = cell.results(&self.ctx)[0];
        Operation::replace_operand(cell.get_operation(), &self.ctx, index, result);
        self.finish(&[]);
    }
}

#[test]
fn cycles_must_pass_through_state() {
    for (def, inputs, index) in [
        ("nand2", vec![0, 1], 1),
        ("buf", vec![0], 0),
        ("clkbuf", vec![2], 0),
        ("dlclkp", vec![2, 0], 0),
    ] {
        let mut n = Net::new();
        n.feedback(def, &inputs, index);
        n.assert_invalid("cycle");
    }
    for (def, inputs, index) in [
        ("dfrbp", vec![2, 0, 3], 1),
        ("dlxtp", vec![2, 0], 1),
        ("ram", vec![2, 0], 1),
    ] {
        let mut n = Net::new();
        n.feedback(def, &inputs, index);
        n.check(NetlistForm::Mapped).unwrap();
    }
}

/// An asynchronous reset reaches the output without a clock edge. The path back
/// from the output to the reset goes through a module, whose inputs all reach
/// its outputs as far as the parent knows.
#[test]
fn a_reset_that_depends_on_its_own_flop_is_a_cycle() {
    let mut n = Net::new();
    let (d, clock, reset) = (n.arg(0), n.arg(2), n.arg(3));
    let reg = n.cell("dfrbp", "u_reg", &[clock, d, reset]);
    let q = reg.results(&n.ctx)[0];
    let name = "u_reset".to_string().into();
    let reset_ty = ResetType::get(&n.ctx).into();
    let child = InstanceOp::new(
        &mut n.ctx,
        name,
        id("child").into(),
        vec![q],
        vec![reset_ty],
    );
    append(&n.ctx, n.body, &child);
    n.finish(&[]);
    n.check(NetlistForm::Mapped).unwrap();
    let local = child.get_operation().deref(&n.ctx).get_result(0);
    Operation::replace_operand(reg.get_operation(), &n.ctx, 2, local);
    n.assert_invalid("cycle");
}

#[test]
fn libraries_have_different_names() {
    let mut n = mapped();
    let second = LibraryOp::new(&mut n.ctx, id("lib"));
    let libraries = [n.library, second];
    let result = check_netlist(&n.ctx, &n.module, &libraries, NetlistForm::Mapped);
    let text = result.unwrap_err().disp(&n.ctx).to_string();
    assert_contains(&text, "two libraries named @lib");
}

#[test]
fn an_invalid_library_is_rejected() {
    let mut n = mapped();
    let pins = vec![Pin::input("A")];
    let wrong = wired(&mut n.ctx, "c", CellClass::Combinational, pins, &[]);
    n.library.add(&mut n.ctx, &wrong);
    n.assert_invalid("a combinational cell must have");
}

/// Parse and verify a design of one library and one module.
fn parse_design(ctx: &mut Context, text: &str) -> (LibraryOp, ModuleOp) {
    let stream = state_stream_from_iterator(text.chars(), State::new(ctx, Source::InMemory));
    let (parsed, _) = spaced(Operation::top_level_parser()).parse(stream).unwrap();
    let parsed = Operation::get_op::<DesignOp>(parsed, ctx).unwrap();
    verify_op(&parsed, ctx).unwrap();
    let body = parsed.get_body(ctx, 0);
    let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
    (
        Operation::get_op::<LibraryOp>(ops[0], ctx).unwrap(),
        Operation::get_op::<ModuleOp>(ops[1], ctx).unwrap(),
    )
}

#[test]
fn a_design_survives_print_and_parse() {
    let mut n = mapped();
    let design = n.design();
    let text = design.get_operation().disp(&n.ctx).to_string();

    let mut ctx = context();
    let (library, module) = parse_design(&mut ctx, &text);
    check_netlist(&ctx, &module, &[library], NetlistForm::Mapped).unwrap();
    for (cell, before) in library.cells(&ctx).iter().zip(n.library.cells(&n.ctx)) {
        assert_eq!(cell.pins(&ctx).unwrap(), before.pins(&n.ctx).unwrap());
        assert_eq!(cell.flop(&ctx), before.flop(&n.ctx));
        assert_eq!(cell.is_dont_use(&ctx), before.is_dont_use(&n.ctx));
    }
}

/// The fuzz seed is a printed design. It must be valid, or the fuzzer would
/// start from text that never reaches the checks of the instances.
#[test]
fn the_fuzz_seed_is_a_mapped_design() {
    // Read at run time: a published package does not contain `fuzz/`.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fuzz/seeds/parse_verify/netlist_ops.pliron"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut ctx = context();
    let (library, module) = parse_design(&mut ctx, &text);
    check_netlist(&ctx, &module, &[library], NetlistForm::Mapped).unwrap();
}
