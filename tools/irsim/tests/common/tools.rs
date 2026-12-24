//! The pinned ABC, Yosys, Verilator and Icarus Verilog (`make tools`).

use super::env;
use pliron_circt::synth::Aig;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Tools {
    pub abc: String,
    pub yosys: String,
    pub verilator: String,
    pub iverilog: String,
    /// Runs what `iverilog` makes.
    pub vvp: String,
    /// Where the files of one design go.
    pub dir: PathBuf,
}

/// The `lib/` directory of the pinned `sky130_fd_sc_hd`, or `None` if it is not
/// installed.
pub fn liberty_files() -> Option<PathBuf> {
    let flow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tools.sh");
    let out = Command::new("bash")
        .arg("-c")
        .arg(r#"source "$1" && printf '%s' "$SKY130_HD""#)
        .arg("bash")
        .arg(flow)
        .output()
        .expect("run bash");
    let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).into_owned()).join("lib");
    if dir.is_dir() {
        return Some(dir);
    }
    assert!(
        env("REQUIRE_TOOLS", "0") != "1",
        "sky130_fd_sc_hd is not installed: run 'make tools'"
    );
    eprintln!("sky130_fd_sc_hd is not installed: skipping");
    None
}

/// The directory of `make benchmarks`, or `None` if it is not there.
pub fn benchmarks() -> Option<PathBuf> {
    let flow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tools.sh");
    let command = r#"source "$1" && printf '%s' "$TOOLS_DIR/benchmarks""#;
    let mut bash = Command::new("bash");
    let out = bash.args(["-c", command, "bash"]).arg(flow).output();
    let out = out.expect("run bash");
    let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).into_owned());
    if dir.is_dir() {
        return Some(dir);
    }
    assert!(
        env("REQUIRE_TOOLS", "0") != "1",
        "the benchmarks are not here: run 'make benchmarks'"
    );
    eprintln!("the benchmarks are not here: skipping");
    None
}

impl Tools {
    /// The pinned tools, or `None` if they are not installed.
    pub fn find(test: &str, design: &str) -> Option<Self> {
        let flow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tools.sh");
        let out = Command::new("bash")
            .arg("-c")
            .arg(r#"source "$1" && printf '%s\n' "$ABC" "$YOSYS" "$VERILATOR_PINNED" "$SUITE_DIR"/bin/{iverilog,vvp}"#)
            .arg("bash")
            .arg(flow)
            .output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let text = text.unwrap_or_default();
        let paths: Vec<&str> = text.lines().filter(|p| Path::new(p).exists()).collect();
        let [abc, yosys, verilator, iverilog, vvp] = paths.as_slice() else {
            assert!(
                env("REQUIRE_TOOLS", "0") != "1",
                "ABC, Yosys, Verilator and Icarus are not installed: run 'make tools'"
            );
            eprintln!("ABC, Yosys, Verilator and Icarus are not installed: skipping {design}");
            return None;
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{design}"));
        std::fs::create_dir_all(&dir).expect("create the directory");
        Some(Tools {
            abc: abc.to_string(),
            yosys: yosys.to_string(),
            verilator: verilator.to_string(),
            iverilog: iverilog.to_string(),
            vvp: vvp.to_string(),
            dir,
        })
    }

    /// The Verilog models of the cells, next to the Liberty files.
    pub fn models(&self) -> PathBuf {
        let lib = liberty_files().expect("the library");
        lib.with_file_name("verilog")
    }

    pub fn write(&self, file: &str, aig: &Aig) {
        let bytes = aig.write().expect("a valid graph");
        std::fs::write(self.dir.join(file), bytes).expect("write the file");
    }

    pub fn run(&self, program: &str, flags: &[&str], commands: &str) -> String {
        let out = Command::new(program)
            .args(flags)
            .arg(commands)
            .current_dir(&self.dir)
            .output()
            .expect("run the tool");
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(out.status.success(), "'{commands}' failed:\n{text}");
        text
    }

    /// Check the netlist `<top>.v` with Verilator and the models of the cells.
    /// Returns its complaints, of which there are none if all is well.
    pub fn lint(&self, top: &str, models: &Path) -> String {
        // Only the netlist is checked, not the models.
        let config = r#"`verilator_config
lint_off -file "*/primitives.v"
lint_off -file "*/sky130_fd_sc_hd.v"
"#;
        std::fs::write(self.dir.join("models.vlt"), config).expect("write the file");
        let out = Command::new(&self.verilator)
            // FUNCTIONAL selects the models without delays.
            .args(["--lint-only", "-Wall", "-DFUNCTIONAL", "-DUNIT_DELAY="])
            .args(["--timescale", "1ns/1ps", "--top-module", top])
            // An open output is written as `.LO()`, which says that it is meant.
            .arg("-Wno-PINCONNECTEMPTY")
            // This version reports it in its own translation of the tables of the
            // flops. It is about processes, and a netlist has none.
            .arg("-Wno-BLKANDNBLK")
            .arg("models.vlt")
            .arg(format!("{top}.v"))
            .arg(models.join("primitives.v"))
            .arg(models.join("sky130_fd_sc_hd.v"))
            .current_dir(&self.dir)
            .output()
            .expect("run Verilator");
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8_lossy(&text).into_owned();
        let complaints: Vec<&str> = text.lines().filter(|l| l.starts_with('%')).collect();
        assert_eq!(out.status.success(), complaints.is_empty(), "{text}");
        complaints.join("\n")
    }

    /// Whether the solver of Yosys proves that two files are equivalent. It shares
    /// no code with ABC, and is much slower.
    pub fn equivalent_by_yosys(&self, a: &str, b: &str) -> bool {
        let script = format!(
            "read_aiger -module_name a {a}; read_aiger -module_name b {b}; \
             miter -equiv -flatten a b both; hierarchy -top both; opt -full; \
             sat -prove trigger 0 both"
        );
        let text = self.run(&self.yosys, &["-p"], &script);
        let yes = text.contains("SAT proof finished - no model found: SUCCESS!");
        assert!(
            yes || text.contains("SAT proof finished - model found: FAIL!"),
            "Yosys gave no answer for {a} and {b}:\n{text}"
        );
        yes
    }

    /// Whether ABC proves that two files are equivalent. It must say either
    /// that they are or that they are not: its exit code is 0 also when it
    /// cannot read a file.
    pub fn equivalent(&self, a: &str, b: &str) -> bool {
        let text = self.run(&self.abc, &["-c"], &format!("cec {a} {b}"));
        let yes = text.contains("Networks are equivalent");
        assert!(
            yes || text.contains("Networks are NOT EQUIVALENT"),
            "ABC gave no answer for {a} and {b}:\n{text}"
        );
        yes
    }
}
