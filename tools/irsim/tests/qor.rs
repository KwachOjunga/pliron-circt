//! The quality of results (QoR) of technology mapping: area, delay and runtime
//! for every benchmark, on `sky130_fd_sc_hd`.
//!
//! The benchmarks are the 20 circuits of EPFL, the 11 of ISCAS'85, and the logic of
//! R1–R5 between the registers. Each mapper gets the same graph. What it returns is
//! measured, and proved equal to the graph, by ABC in a new process, so that every
//! mapper is measured in the same way. Only `hyp` is too large for a proof.
//!
//! The mappers are:
//!
//! | Name | What it does |
//! |---|---|
//! | `map` | ABC, for delay first |
//! | `amap` | ABC, for area only |
//! | `amap-same` | the same without `dch`, which finds other ways to build the logic |
//! | `map-same` | `map` without `dch` |
//! | `own-delay` | `Cover`, for delay first, to compare with `map-same` |
//! | `own` | `Cover`, for area only. It has nothing like `dch`, so `amap-same` is the fair comparison, and `amap` the goal |
//!
//! The cells, area and delay must be those in `qor.csv`: ABC is pinned, so another
//! number means that the graph, the library or the measurement changed. With
//! `UPDATE_QOR=1` the file is written instead. The runtime is only reported. The
//! table is in `target/qor/<suite>.md`.
//!
//! Needs `make tools` and `make benchmarks`. With `REQUIRE_TOOLS=1` the test fails
//! without them. By default it is skipped, with a message.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use common::circuits::{Circuit, files};
use common::env;
use common::mapping::{CORNER, DONT_USE, delays, library, strict_aig};
use common::tools::{Tools, benchmarks, liberty_files};
use pliron::{builtin::op_interfaces::SymbolOpInterface, context::Context};
use pliron_circt::netlist::{
    Abc, Cones, Cover, CoverEffort, CoverTiming, GateDelays, GateSet, Pin,
};
use pliron_circt::synth::{Aig, AigLit};

/// A name, and the commands of ABC from a structurally hashed graph to cells.
const MAPPERS: [(&str, &str); 6] = [
    ("map", "dch; map"),
    ("amap", "dch; amap"),
    ("amap-same", "amap"),
    (OWN, ""),
    ("map-same", "map"),
    (OWN_DELAY, ""),
];

/// The mapper that is not ABC.
const OWN: &str = "own";
/// The same, for delay.
const OWN_DELAY: &str = "own-delay";

/// A circuit of 214335 nodes and 24801 levels. `dch` takes more than 15 minutes for
/// it, and so does the proof. It is mapped without `dch`, and is not proved.
const TOO_LARGE: &str = "hyp";

/// `amap` stops at a graph with this many levels.
const AMAP_LEVELS: u32 = 4094;

/// What mapper `m` does with a circuit. `None` if it cannot.
fn commands(circuit: &Circuit, m: usize) -> Option<&'static str> {
    match MAPPERS[m] {
        ("amap" | "amap-same", _) if circuit.levels() >= AMAP_LEVELS => None,
        ("map", _) if circuit.name == TOO_LARGE => Some("map"),
        (_, commands) => Some(commands),
    }
}

/// What a mapper made of a circuit.
struct Quality {
    cells: usize,
    /// In square micrometres.
    area: f64,
    /// Of the slowest path, in picoseconds, from tables, without wires.
    delay: f64,
    /// In seconds, without reading the library.
    runtime: f64,
}

/// The number after the first `label` in `text`.
fn after(text: &str, label: &str) -> f64 {
    let rest = text.split_once(label).map(|(_, rest)| rest);
    let word = rest.and_then(|r| r.split_whitespace().next());
    let number = word.and_then(|w| w.parse().ok());
    number.unwrap_or_else(|| panic!("no number after '{label}' in:\n{text}"))
}

fn read_library() -> String {
    let excluded = DONT_USE.lines().filter(|l| !l.starts_with('#'));
    let excluded: String = excluded.map(|c| format!("-X {c} ")).collect();
    format!("read_lib {excluded}cells.lib")
}

/// Map `<name>.aig` to `<name>.<mapper>.blif`, and return the time in seconds.
fn map(tools: &Tools, name: &str, mapper: &str, commands: &str) -> f64 {
    let read = read_library();
    let script = format!(
        "{read}; read_aiger {name}.aig; strash; time; {commands}; time; topo; \
         write_blif {name}.{mapper}.blif"
    );
    let text = tools.run(&tools.abc, &["-c"], &script);
    // Each `time` prints the time since the last one.
    let (_, second) = text.rsplit_once("elapse:").expect("two times");
    after(&format!("elapse:{second}"), "elapse:")
}

/// Our cells, with the names of their pins.
struct Own {
    gates: GateSet,
    delays: GateDelays,
    pins: HashMap<String, (Vec<String>, Vec<String>)>,
}

impl Own {
    fn new() -> Self {
        let ctx = &mut Context::new();
        pliron_circt::register_all(ctx);
        let abc = Abc {
            program: "abc".into(),
            liberty: liberty_files().expect("the library").join(CORNER),
        };
        let library = library(ctx, &abc);
        let names = |pins: Vec<Pin>| pins.iter().map(|p| String::from(p.name.clone())).collect();
        let pins = library.cells(ctx).into_iter().map(|cell| {
            let inputs = names(cell.inputs(ctx).expect("inputs"));
            let outputs = names(cell.outputs(ctx).expect("outputs"));
            (cell.get_symbol_name(ctx).to_string(), (inputs, outputs))
        });
        let pins = pins.collect();
        let gates = GateSet::new(ctx, &library);
        let (delays, _) = delays(ctx, &library, &gates, &abc.liberty);
        Own {
            pins,
            gates,
            delays,
        }
    }

    /// Map a graph to `<name>.<mapper>.blif`, and return the time in seconds.
    fn map(&self, tools: &Tools, circuit: &Circuit, mapper: &str) -> f64 {
        let start = Instant::now();
        let effort = CoverEffort::default();
        let cover = if mapper == OWN {
            Cover::new(&circuit.aig, &self.gates, effort)
        } else {
            let timing = CoverTiming::fastest(&self.delays);
            Cover::with_timing(&circuit.aig, &self.gates, effort, &timing)
        };
        let time = start.elapsed().as_secs_f64();
        let text = self.write(&circuit.aig, &cover.expect("a cover"));
        let file = tools.dir.join(format!("{}.{mapper}.blif", circuit.name));
        std::fs::write(file, text).expect("write the cells");
        time
    }

    fn write(&self, aig: &Aig, cover: &Cover) -> String {
        // ABC compares inputs and outputs by name, and gives these to those without.
        let name = |own: &Option<String>, kind: &str, i: usize, of: usize| {
            let digits = of.saturating_sub(1).to_string().len();
            own.clone().unwrap_or_else(|| format!("{kind}{i:0digits$}"))
        };
        let inputs = aig.inputs.iter().enumerate();
        let inputs: Vec<String> = inputs
            .map(|(i, own)| name(own, "pi", i, aig.inputs.len()))
            .collect();
        let outputs = aig.outputs.iter().enumerate();
        let outputs: Vec<String> = outputs
            .map(|(i, o)| name(&o.name, "po", i, aig.outputs.len()))
            .collect();
        // A net that a cell drives has the name of the output that it is. ABC would put a
        // buffer between two names.
        let mut named: HashMap<AigLit, &String> = HashMap::new();
        for (lit, name) in cover.outputs.iter().zip(&outputs) {
            if cover.cells.iter().any(|c| c.output == *lit) {
                named.entry(*lit).or_insert(name);
            }
        }
        let net = |lit: AigLit| {
            if let Some(name) = named.get(&lit) {
                return (*name).clone();
            }
            let input = (lit.var() as usize)
                .checked_sub(1)
                .and_then(|i| inputs.get(i));
            match input {
                _ if lit == AigLit::TRUE => "net_one".into(),
                _ if lit == AigLit::FALSE => "net_zero".into(),
                Some(name) if !lit.is_inverted() => name.clone(),
                _ => format!("net_{}", lit.code()),
            }
        };
        let mut text = format!(
            ".model top\n.inputs {}\n.outputs {}\n",
            inputs.join(" "),
            outputs.join(" ")
        );
        let mut constants = String::new();
        for (value, cell) in [(false, "_const0_"), (true, "_const1_")] {
            let lit = AigLit::constant(value);
            let read = cover.cells.iter().any(|c| c.inputs.contains(&lit));
            if read || cover.outputs.contains(&lit) {
                writeln!(constants, ".gate {cell} z={}", net(lit)).unwrap();
            }
        }
        text += &constants;
        for cell in &cover.cells {
            let gate = cell.gate;
            let (inputs, outputs) = &self.pins[&gate.cell];
            write!(text, ".gate {}", gate.cell).unwrap();
            for (pin, lit) in gate.inputs.iter().zip(&cell.inputs) {
                write!(text, " {}={}", inputs[*pin], net(*lit)).unwrap();
            }
            writeln!(text, " {}={}", outputs[gate.output], net(cell.output)).unwrap();
        }
        // Two outputs can be the same net, and an output can be an input.
        for (name, lit) in outputs.iter().zip(&cover.outputs) {
            if *name != net(*lit) {
                writeln!(text, ".short {} {name}", net(*lit)).unwrap();
            }
        }
        text + ".end\n"
    }
}

/// Measure a mapped file, and prove that it equals `<name>.aig`, unless that takes
/// too long.
fn measure(tools: &Tools, name: &str, mapped: &str) -> (usize, f64, f64) {
    let read = read_library();
    let mut script = format!("{read}; read -m {mapped}; topo; stime");
    let proved = name != TOO_LARGE;
    if proved {
        script += &format!("; cec -n {name}.aig");
    }
    let text = tools.run(&tools.abc, &["-c"], &script);
    let equal = text.contains("Networks are equivalent");
    assert!(equal || !proved, "{mapped}: {text}");
    let line = text.lines().find(|l| l.contains("Gates ="));
    let line = line.unwrap_or_else(|| panic!("{mapped}: {text}"));
    // ABC writes the numbers with colours.
    let mut plain = String::new();
    for part in line.split('\x1b') {
        plain.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    let cells = after(&plain, "Gates =") as usize;
    (cells, after(&plain, "Area ="), after(&plain, "Delay ="))
}

/// Run every mapper on every circuit, as many at once as there are processors.
fn run(tools: &Tools, own: &Own, circuits: &[Circuit]) -> BTreeMap<(usize, usize), Quality> {
    let jobs = (0..circuits.len()).flat_map(|c| (0..MAPPERS.len()).map(move |m| (c, m)));
    let jobs = jobs.filter(|(c, m)| commands(&circuits[*c], *m).is_some());
    let mut jobs: Vec<(usize, usize)> = jobs.collect();
    // The largest first, from the end.
    jobs.sort_by_key(|(c, _)| circuits[*c].aig.ands.len());
    let (jobs, results) = (Mutex::new(jobs), Mutex::new(BTreeMap::new()));
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = env("QOR_JOBS", &cpus.to_string());
    let threads: usize = threads.parse().expect("a number in QOR_JOBS");
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let job = jobs.lock().expect("the jobs").pop();
                    let Some((c, m)) = job else { return };
                    let name = &circuits[c].name;
                    let commands = commands(&circuits[c], m).expect("commands");
                    let runtime = match MAPPERS[m].0 {
                        mapper @ (OWN | OWN_DELAY) => own.map(tools, &circuits[c], mapper),
                        mapper => map(tools, name, mapper, commands),
                    };
                    let mapped = format!("{name}.{}.blif", MAPPERS[m].0);
                    let (cells, area, delay) = measure(tools, name, &mapped);
                    let quality = Quality {
                        cells,
                        area,
                        delay,
                        runtime,
                    };
                    results.lock().expect("results").insert((c, m), quality);
                }
            });
        }
    });
    results.into_inner().expect("the results")
}

/// The table for people, and the lines of `qor.csv`.
fn tables(
    suite: &str,
    circuits: &[Circuit],
    results: &BTreeMap<(usize, usize), Quality>,
) -> (String, Vec<String>) {
    let mut table = format!("### {suite}\n\n| Circuit | ANDs | Levels |");
    for (mapper, _) in MAPPERS {
        write!(
            table,
            " {mapper}: cells | area, µm² | delay, ps | time, s |"
        )
        .unwrap();
    }
    table += "\n|---|--:|--:|";
    table += &"--:|--:|--:|--:|".repeat(MAPPERS.len());
    table.push('\n');
    let mut lines = vec![];
    for (c, circuit) in circuits.iter().enumerate() {
        let name = &circuit.name;
        let (ands, depth) = (circuit.aig.ands.len(), circuit.levels());
        write!(table, "| {name} | {ands} | {depth} |").unwrap();
        for (m, (mapper, _)) in MAPPERS.into_iter().enumerate() {
            let Some(q) = results.get(&(c, m)) else {
                table += " – | – | – | – |";
                continue;
            };
            let mark = if name == TOO_LARGE { " *" } else { "" };
            let (cells, area, delay, time) = (q.cells, q.area, q.delay, q.runtime);
            write!(
                table,
                " {cells} | {area:.0} | {delay:.0} | {time:.2}{mark} |"
            )
            .unwrap();
            lines.push(format!(
                "{suite},{name},{mapper},{cells},{area:.2},{delay:.2}"
            ));
        }
        table.push('\n');
    }
    if circuits.iter().any(|c| c.name == TOO_LARGE) {
        table += "\n\\* without `dch`, and not proved equal, as each takes more than 15 minutes.\n";
        table += "– : `amap` stops at 4094 levels.\n";
    }
    (table, lines)
}

/// Compare with the lines of `suite` in `qor.csv`, or write them.
fn compare(suite: &str, lines: &[String]) {
    static FILE: Mutex<()> = Mutex::new(());
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/qor.csv");
    let _only_one = FILE.lock();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let of_suite = |l: &&str| l.starts_with(&format!("{suite},"));
    if env("UPDATE_QOR", "0") != "1" {
        let expected: Vec<&str> = text.lines().filter(of_suite).collect();
        assert_eq!(lines, expected, "see UPDATE_QOR in this file");
        return;
    }
    let others = text.lines().skip(1).filter(|l| !of_suite(l));
    let mut all: Vec<String> = others.map(str::to_string).collect();
    all.extend_from_slice(lines);
    all.sort_by_key(|l| l.split(',').next().map(str::to_string));
    let header = "suite,circuit,mapper,cells,area_um2,delay_ps";
    std::fs::write(&path, format!("{header}\n{}\n", all.join("\n"))).expect("write qor.csv");
}

fn check(suite: &str, circuits: &[Circuit]) {
    let Some(tools) = Tools::find("qor", suite) else {
        return;
    };
    let library = liberty_files().expect("the library").join(CORNER);
    std::fs::copy(library, tools.dir.join("cells.lib")).expect("copy the library");
    for circuit in circuits {
        tools.write(&format!("{}.aig", circuit.name), &circuit.aig);
    }
    let results = run(&tools, &Own::new(), circuits);
    let (table, lines) = tables(suite, circuits, &results);
    println!("{table}");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).with_file_name("qor");
    std::fs::create_dir_all(&dir).expect("create the directory");
    std::fs::write(dir.join(format!("{suite}.md")), table).expect("write the table");
    compare(suite, &lines);
}

#[test]
fn qor_iscas85() {
    let Some(dir) = benchmarks() else { return };
    let circuits = files(&dir.join("iscas85"));
    assert_eq!(circuits.len(), 11);
    check("iscas85", &circuits);
}

#[test]
fn qor_epfl() {
    let Some(dir) = benchmarks() else { return };
    let circuits = files(&dir.join("epfl"));
    assert_eq!(circuits.len(), 20);
    check("epfl", &circuits);
}

#[test]
fn qor_corpus() {
    let circuit = |design: &str| {
        let ctx = &mut Context::new();
        pliron_circt::register_all(ctx);
        let module = strict_aig(ctx, design);
        let cones = Cones::new(ctx, &module).expect("the logic");
        Circuit {
            name: design.to_string(),
            aig: cones.aig,
        }
    };
    check("corpus", &["R1", "R2", "R3", "R4", "R5"].map(circuit));
}
