//! Tests of the timer and of the sizing on small netlists. `tools/irsim/tests/timer.rs`
//! compares real ones with OpenSTA.

// The numbers are small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use pliron::r#type::TypeHandle;

use super::*;
use crate::{
    hw::OutputOp,
    netlist::{read_liberty, read_timing},
    seq::ClockType,
    synth::truth_table_tests::Random,
    test_support::{arg, context, int_ty, module},
};

/// A cell with a delay of `base + resistance * load + slew / 10`, where a falling edge
/// takes 1 more, and a slew of `resistance * load`.
fn gate(name: &str, area: u32, pins: &[&str], function: &str, sense: &str, r: f64) -> String {
    let capacitance = f64::from(area);
    let table = |base: f64| {
        let at = |slew: f64, load: f64| base + r * load + slew / 10.0;
        let (a, b, c, d) = (at(0.0, 0.0), at(0.0, 10.0), at(10.0, 0.0), at(10.0, 10.0));
        format!("(t) {{ values (\"{a}, {b}\", \"{c}, {d}\"); }}")
    };
    let slew = format!("(t) {{ values (\"0, {s}\", \"0, {s}\"); }}", s = r * 10.0);
    let (rise, fall) = (table(1.0), table(2.0));
    let inputs = pins
        .iter()
        .map(|p| format!("pin ({p}) {{ direction : input; capacitance : {capacitance}; }}\n"));
    let arcs = pins.iter().map(|p| {
        format!(
            "timing () {{ related_pin : {p}; timing_sense : {sense}; cell_rise {rise}
             cell_fall {fall} rise_transition {slew} fall_transition {slew} }}\n"
        )
    });
    format!(
        "cell ({name}) {{ area : {area}; {} pin (Y) {{ direction : output;
         max_capacitance : {}; max_transition : 9; function : \"{function}\"; {} }} }}\n",
        inputs.collect::<String>(),
        10.0 * capacitance,
        arcs.collect::<String>()
    )
}

fn liberty() -> String {
    let mut cells = String::new();
    for (size, r) in [(1, 1.0), (2, 0.5), (4, 0.25)] {
        cells += &gate(
            &format!("inv_{size}"),
            size,
            &["A"],
            "!A",
            "negative_unate",
            r,
        );
        cells += &gate(
            &format!("buf_{size}"),
            size,
            &["A"],
            "A",
            "positive_unate",
            r,
        );
        let nand = format!("nand_{size}");
        cells += &gate(&nand, size, &["A", "B"], "!(A & B)", "negative_unate", r);
    }
    // The same pins as a NAND, but another function.
    cells += &gate("nor_1", 1, &["A", "B"], "!(A | B)", "negative_unate", 1.0);
    let edge = "(scalar) { values (\"3\"); }";
    let setup = "(scalar) { values (\"0.5\"); }";
    format!(
        "library (l) {{ time_unit : \"1ns\"; capacitive_load_unit (1, pf);
         lu_table_template (t) {{ variable_1 : input_net_transition;
           variable_2 : total_output_net_capacitance; index_1 (\"0, 10\"); index_2 (\"0, 10\"); }}
         {cells}
         cell (dff) {{ area : 5; ff (IQ, IQN) {{ clocked_on : \"C\"; next_state : \"D\"; }}
           pin (C) {{ direction : input; clock : true; capacitance : 1; }}
           pin (D) {{ direction : input; capacitance : 1;
             timing () {{ related_pin : C; timing_type : setup_rising;
               rise_constraint {setup} fall_constraint {setup} }} }}
           pin (Q) {{ direction : output; function : \"IQ\";
             timing () {{ related_pin : C; timing_type : rising_edge;
               timing_sense : non_unate; cell_rise {edge} cell_fall {edge}
               rise_transition {edge} fall_transition {edge} }} }} }}
         cell (icg) {{ area : 5; clock_gating_integrated_cell : \"latch_posedge\";
           pin (C) {{ direction : input; clock : true; clock_gate_clock_pin : true;
             capacitance : 1; }}
           pin (E) {{ direction : input; clock_gate_enable_pin : true; capacitance : 1;
             timing () {{ related_pin : C; timing_type : setup_rising;
               rise_constraint {setup} fall_constraint {setup} }} }}
           pin (G) {{ direction : output; clock_gate_out_pin : true; max_capacitance : 2;
             timing () {{ related_pin : C; timing_sense : positive_unate;
               cell_rise {edge} cell_fall {edge}
               rise_transition {edge} fall_transition {edge} }} }} }} }}"
    )
}

const OPTIONS: TimerOptions = TimerOptions {
    period: 100.0,
    clock_slew: 0.0,
    input_delay: 0.0,
    input_slew: 0.0,
    output_delay: 0.0,
    output_load: 2.0,
    wire_load: 0.0,
};

struct Design {
    ctx: Context,
    library: LibraryOp,
    timing: LibraryTiming,
    module: ModuleOp,
}

impl Design {
    /// A module with a clock and `inputs` other inputs.
    fn new(inputs: usize) -> Self {
        let mut ctx = context();
        let text = liberty();
        let name = "cells".try_into().unwrap();
        let library = read_liberty(&mut ctx, name, &text).unwrap().library;
        let mut types: Vec<TypeHandle> = vec![ClockType::get(&ctx).into()];
        types.extend((0..inputs).map(|_| int_ty(&ctx, 1)));
        let (module, _) = module(&mut ctx, "top", types);
        let timing = read_timing(&text).unwrap();
        Design {
            ctx,
            library,
            timing,
            module,
        }
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.module.get_body(&self.ctx), index)
    }

    fn cell(&mut self, kind: &str, nets: &[Value]) -> Value {
        let ctx = &mut self.ctx;
        let body = self.module.get_body(ctx);
        let name = format!("u{}", body.deref(ctx).iter(ctx).count());
        let def = self.library.cell(ctx, kind).unwrap();
        let cell = CellOp::new(ctx, &self.library, &def, &name, nets.to_vec()).unwrap();
        cell.get_operation().insert_at_back(body, ctx);
        cell.results(ctx)[0]
    }

    fn finish(&mut self, outputs: &[Value]) {
        let body = self.module.get_body(&self.ctx);
        let output = OutputOp::new(&mut self.ctx, outputs.to_vec());
        output.get_operation().insert_at_back(body, &self.ctx);
    }

    fn timer(&self, options: TimerOptions) -> Timer<'_> {
        Timer::new(
            &self.ctx,
            &self.module,
            &self.library,
            &self.timing,
            options,
        )
        .unwrap()
    }

    fn kinds(&self) -> Vec<String> {
        let body = self.module.get_body(&self.ctx).deref(&self.ctx);
        let cells = body.iter(&self.ctx);
        let cells = cells.filter_map(|op| Operation::get_op::<CellOp>(op, &self.ctx));
        cells
            .map(|c| c.cell(&self.ctx).unwrap().cell.to_string())
            .collect()
    }

    fn size(&mut self, options: TimerOptions) -> Sizing {
        let (ctx, timing) = (&mut self.ctx, &self.timing);
        size_cells(ctx, &self.module, &self.library, timing, options, "buf_1").unwrap()
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn both_edges_go_through_a_chain() {
    let mut d = Design::new(1);
    let a = d.cell("inv_1", &[d.arg(1)]);
    let b = d.cell("inv_2", &[a]);
    d.finish(&[b]);
    let timer = d.timer(OPTIONS);
    let edges: Vec<[f64; 2]> = timer.arrivals().map(|(_, _, a)| a).collect();
    // The first drives 2: 1 + 2 and 2 + 2. Its slew is 2, and adds 0.2. The second also
    // drives 2, with half the resistance. It rises when the first falls.
    let expected = [[3.0, 4.0], [4.0 + 2.2, 3.0 + 3.2]];
    for (found, expected) in edges.iter().flatten().zip(expected.iter().flatten()) {
        assert!(close(*found, *expected), "{edges:?}");
    }
    assert!(close(timer.worst_slack(), 100.0 - 6.2));
    let slews: Vec<[f64; 2]> = timer.slews().map(|(_, _, s)| s).collect();
    assert_eq!(slews, [[2.0; 2], [1.0; 2]]);
}

#[test]
fn a_flop_starts_and_ends_paths() {
    let mut d = Design::new(1);
    let q = d.cell("dff", &[d.arg(0), d.arg(1)]);
    let y = d.cell("inv_1", &[q]);
    d.cell("dff", &[d.arg(0), y]);
    d.finish(&[]);
    let options = TimerOptions {
        input_delay: 7.0,
        ..OPTIONS
    };
    let timer = d.timer(options);
    // 3 for the flop, 2 + 1 + 0.3 for the inverter, and 0.5 before the edge. The other
    // path has 7 and 0.5.
    assert!(close(timer.worst_slack(), 100.0 - 7.5));
    let timer = d.timer(OPTIONS);
    assert!(close(timer.worst_slack(), 100.0 - 6.8));
}

#[test]
fn a_flop_can_feed_itself_but_a_gate_cannot() {
    let mut d = Design::new(1);
    let q = d.cell("dff", &[d.arg(0), d.arg(1)]);
    let y = d.cell("inv_1", &[q]);
    d.finish(&[y]);
    let flop = q.defining_op().unwrap();
    Operation::replace_operand(flop, &d.ctx, 1, y);
    assert!(d.timer(OPTIONS).worst_slack() > 0.0);
    let gate = y.defining_op().unwrap();
    Operation::replace_operand(gate, &d.ctx, 0, y);
    let (ctx, timing) = (&d.ctx, &d.timing);
    let error = Timer::new(ctx, &d.module, &d.library, timing, OPTIONS).err();
    assert!(error.unwrap().to_string().contains("loop"));
}

#[test]
fn a_clock_gate_ends_a_path_and_its_clock_is_left_alone() {
    let mut d = Design::new(2);
    let enable = d.cell("inv_1", &[d.arg(2)]);
    let gated = d.cell("icg", &[d.arg(0), enable]);
    // Much more than the gate can drive.
    let states: Vec<Value> = (0..9).map(|_| d.cell("dff", &[gated, d.arg(1)])).collect();
    d.finish(&states[..1]);
    let options = TimerOptions {
        input_delay: 7.0,
        ..OPTIONS
    };
    // The inverter takes 2 + 1, and the enable must be there 0.5 before the edge.
    let timer = d.timer(options);
    assert!(close(timer.worst_slack(), 100.0 - 10.5));
    assert!(timer.violations().is_empty());
    // The flops start at the edge, as those on the clock do.
    let arrival = timer.arrivals().last().unwrap().2;
    assert_eq!(arrival, [3.0; 2]);
    let sizing = d.size(options);
    assert_eq!((sizing.buffers, sizing.violations), (0, [0, 0]));
}

/// Random gates, and flops between them.
fn random_design(random: &mut Random, cells: usize) -> Design {
    let mut d = Design::new(4);
    let mut nets: Vec<Value> = (1..5).map(|i| d.arg(i)).collect();
    for _ in 0..cells {
        let mut pick = || nets[nets.len() - 1 - random.below(nets.len().min(12))];
        let (a, b) = (pick(), pick());
        let net = match random.below(8) {
            0 => d.cell("dff", &[d.arg(0), a]),
            1 | 2 => d.cell("inv_1", &[a]),
            3 => d.cell("nor_1", &[a, b]),
            4 => d.cell("nand_4", &[a, b]),
            _ => d.cell("nand_1", &[a, b]),
        };
        nets.push(net);
    }
    let outputs = nets[nets.len() - 4..].to_vec();
    d.finish(&outputs);
    d
}

#[test]
fn an_update_is_the_same_as_a_new_analysis() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..20 {
        let d = random_design(&mut random, 60);
        let mut timer = d.timer(OPTIONS);
        let sizes = sizing::Sizes::new(&d.ctx, &mut timer).unwrap();
        for _ in 0..30 {
            let instance = random.below(timer.instances.len());
            let choice = sizes.of(&timer, instance).to_vec();
            let Some(size) = choice.get(random.below(choice.len().max(1))) else {
                continue;
            };
            timer.replace(instance, *size);
            let mut fresh = timer.nets.clone();
            std::mem::swap(&mut fresh, &mut timer.nets);
            for net in 0..timer.nets.len() {
                timer.find_load(net);
            }
            timer.update_all();
            for (new, old) in timer.nets.iter().zip(&fresh) {
                assert_eq!((new.arrival, new.slew), (old.arrival, old.slew));
                assert_eq!(new.load, old.load);
            }
        }
    }
}

#[test]
fn only_the_same_function_is_another_size() {
    let mut d = Design::new(2);
    let y = d.cell("nand_1", &[d.arg(1), d.arg(2)]);
    let z = d.cell("nor_1", &[y, y]);
    d.finish(&[z]);
    d.library.mark_dont_use(&d.ctx, "nand_4").unwrap();
    let mut timer = d.timer(OPTIONS);
    let sizes = sizing::Sizes::new(&d.ctx, &mut timer).unwrap();
    let names = |instance: usize| -> Vec<String> {
        let sizes = sizes.of(&timer, instance).iter();
        sizes.map(|m| timer.models[*m].cell.to_string()).collect()
    };
    assert_eq!(names(0), ["nand_1", "nand_2"]);
    assert_eq!(names(1), ["nor_1"]);
}

#[test]
fn a_slow_path_gets_stronger_cells_and_a_fast_one_weaker_ones() {
    let mut d = Design::new(1);
    let mut net = d.arg(1);
    for _ in 0..3 {
        net = d.cell("inv_1", &[net]);
    }
    d.finish(&[net]);
    let options = TimerOptions {
        output_load: 8.0,
        ..OPTIONS
    };
    let slack = d.timer(options).worst_slack();
    let tight = TimerOptions {
        period: 100.0 - slack - 1.0,
        ..options
    };
    let sizing = d.size(tight);
    assert!(close(sizing.slack[0], -1.0));
    assert!(sizing.slack[1] >= 0.0, "{sizing:?}");
    assert!(close(d.timer(tight).worst_slack(), sizing.slack[1]));
    assert!(d.kinds().iter().any(|k| k != "inv_1"));
    // With time to spare they become small again.
    let sizing = d.size(options);
    assert_eq!(d.kinds(), ["inv_1"; 3]);
    assert!(sizing.area[1] < sizing.area[0]);
}

#[test]
fn an_instance_with_dont_touch_stays() {
    let mut d = Design::new(1);
    let y = d.cell("inv_4", &[d.arg(1)]);
    d.finish(&[y]);
    let cell = Operation::get_op::<CellOp>(y.defining_op().unwrap(), &d.ctx).unwrap();
    cell.set_attr_dont_touch(&d.ctx, true.into());
    assert_eq!(d.size(OPTIONS).resized, 0);
    assert_eq!(d.kinds(), ["inv_4"]);
}

#[test]
fn a_net_with_too_much_load_gets_a_stronger_cell_and_then_buffers() {
    for (readers, buffers) in [(8, false), (30, false), (200, true)] {
        let mut d = Design::new(1);
        let y = d.cell("inv_1", &[d.arg(1)]);
        let ends: Vec<Value> = (0..readers).map(|_| d.cell("inv_1", &[y])).collect();
        d.finish(&ends);
        let sizing = d.size(TimerOptions {
            period: 1000.0,
            ..OPTIONS
        });
        assert_eq!(sizing.violations[1], 0, "{readers}: {sizing:?}");
        assert_eq!(sizing.buffers > 0, buffers, "{readers}: {sizing:?}");
        assert!(d.timer(OPTIONS).violations().is_empty());
    }
}

#[test]
fn sizing_random_designs_keeps_its_promises() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for _ in 0..15 {
        let mut d = random_design(&mut random, 60);
        let slack = d.timer(OPTIONS).worst_slack();
        let options = TimerOptions {
            period: (100.0 - slack) * 0.9,
            ..OPTIONS
        };
        let sizing = d.size(options);
        let timer = d.timer(options);
        assert!(close(timer.worst_slack(), sizing.slack[1]));
        assert_eq!(timer.violations().len(), sizing.violations[1]);
        assert_eq!(sizing.violations[1], 0);
        assert!(sizing.slack[1] > sizing.slack[0], "{sizing:?}");
    }
}
