//! The pinned ABC and Yosys (`make tools`).

use super::env;
use pliron_circt::synth::Aig;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Tools {
    pub abc: String,
    pub yosys: String,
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

impl Tools {
    /// The pinned tools, or `None` if they are not installed.
    pub fn find(test: &str, design: &str) -> Option<Self> {
        let flow = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/tools.sh");
        let out = Command::new("bash")
            .arg("-c")
            .arg(r#"source "$1" && printf '%s\n%s\n' "$ABC" "$YOSYS""#)
            .arg("bash")
            .arg(flow)
            .output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        let text = text.unwrap_or_default();
        let paths: Vec<&str> = text.lines().filter(|p| Path::new(p).exists()).collect();
        let [abc, yosys] = paths.as_slice() else {
            assert!(
                env("REQUIRE_TOOLS", "0") != "1",
                "ABC and Yosys are not installed: run 'make tools'"
            );
            eprintln!("ABC and Yosys are not installed: skipping {design}");
            return None;
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{design}"));
        std::fs::create_dir_all(&dir).expect("create the directory");
        Some(Tools {
            abc: abc.to_string(),
            yosys: yosys.to_string(),
            dir,
        })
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
