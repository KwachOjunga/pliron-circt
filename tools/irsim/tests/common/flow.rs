//! The physical-design tools, in the image of `make flow-pull`.

use super::env;
use std::path::Path;
use std::process::Command;

/// How to run a command where the tools are.
pub struct Flow {
    program: String,
}

impl Flow {
    /// The image, or `None` if it is not here. `FLOW_RUN` can name another program,
    /// which runs its arguments as a command with the environment of the image:
    /// the tools on `PATH`, `PDK_ROOT` and `FLOW_HOME`.
    pub fn find() -> Option<Self> {
        let given = env("FLOW_RUN", "");
        if !given.is_empty() {
            return Some(Flow { program: given });
        }
        let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/image.sh");
        let exists = Command::new(&image).arg("exists").output();
        if exists.is_ok_and(|o| o.status.success()) {
            let program = image.display().to_string();
            return Some(Flow { program });
        }
        assert!(
            env("REQUIRE_FLOW", "0") != "1",
            "the physical-design image is not here: run 'make flow-pull'"
        );
        eprintln!("the physical-design image is not here: skipping");
        None
    }

    /// Run `command` in a shell in `dir`, the only directory it can see.
    pub fn run(&self, dir: &Path, command: &str) -> String {
        let mut run = Command::new(&self.program);
        if self.program.ends_with("image.sh") {
            run.arg("run");
        }
        let out = run.args(["bash", "-c", command]).current_dir(dir).output();
        let out = out.expect("run the tool");
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(out.status.success(), "'{command}' failed:\n{text}");
        text
    }
}
