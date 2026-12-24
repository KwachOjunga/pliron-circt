//! The quality of results (QoR) of technology mapping: area, delay and runtime
//! for every benchmark, on `sky130_fd_sc_hd`.
//!
//! The benchmarks are the 20 circuits of EPFL, the 11 of ISCAS'85, and the logic of
//! R1–R5 between the registers. Each mapper gets the same graph. What it returns is
//! measured, and proved equal to the graph, by ABC in a new process, so that every
//! mapper is measured in the same way. Only `hyp` is too large for a proof.
//!
//! So far the only mapper is ABC itself, in two ways: `map`, which goes for delay
//! first, and `amap`, for area only. They are what a mapper of our own has to beat.
//!
//! The cells, area and delay must be those in `qor.csv`: ABC is pinned, so another
//! number means that the graph, the library or the measurement changed. With
//! `UPDATE_QOR=1` the file is written instead. The runtime is only reported. The
//! table is in `target/qor/<suite>.md`.
//!
//! Needs `make tools` and `make benchmarks`. With `REQUIRE_TOOLS=1` the test fails
//! without them. By default it is skipped, with a message.

mod common;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::env;
use common::mapping::{CORNER, DONT_USE, strict_aig};
use common::tools::{Tools, benchmarks, liberty_files};
use pliron::context::Context;
use pliron_circt::netlist::Cones;
use pliron_circt::synth::{Aig, AigView};

/// A name, and the commands of ABC from a structurally hashed graph to cells.
const MAPPERS: [(&str, &str); 2] = [("map", "dch; map"), ("amap", "dch; amap")];

/// A circuit of 214335 nodes and 24801 levels. `dch` takes more than 15 minutes for
/// it, and so does the proof. It is mapped without `dch`, and is not proved.
const TOO_LARGE: &str = "hyp";

/// `amap` stops at a graph with this many levels.
const AMAP_LEVELS: u32 = 4094;

/// What mapper `m` does with a circuit. `None` if it cannot.
fn commands(circuit: &Circuit, m: usize) -> Option<&'static str> {
    match MAPPERS[m] {
        ("amap", _) if circuit.levels() >= AMAP_LEVELS => None,
        ("map", _) if circuit.name == TOO_LARGE => Some("map"),
        (_, commands) => Some(commands),
    }
}

struct Circuit {
    name: String,
    aig: Aig,
}

impl Circuit {
    fn levels(&self) -> u32 {
        AigView::new(&self.aig).expect("a graph").depth()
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
fn run(tools: &Tools, circuits: &[Circuit]) -> BTreeMap<(usize, usize), Quality> {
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
                    let runtime = map(tools, name, MAPPERS[m].0, commands);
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
    let results = run(&tools, circuits);
    let (table, lines) = tables(suite, circuits, &results);
    println!("{table}");
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).with_file_name("qor");
    std::fs::create_dir_all(&dir).expect("create the directory");
    std::fs::write(dir.join(format!("{suite}.md")), table).expect("write the table");
    compare(suite, &lines);
}

/// The circuits in a directory of `make benchmarks`.
fn files(dir: &Path) -> Vec<Circuit> {
    let entries = std::fs::read_dir(dir).expect("the benchmarks");
    let mut paths: Vec<PathBuf> = entries.map(|e| e.expect("a file").path()).collect();
    paths.sort();
    let read = |path: PathBuf| {
        let bytes = std::fs::read(&path).expect("read a benchmark");
        let name = path.file_stem().expect("a name").to_string_lossy();
        Circuit {
            name: name.into_owned(),
            aig: Aig::read(&bytes).expect("a valid file"),
        }
    };
    paths.into_iter().map(read).collect()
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
