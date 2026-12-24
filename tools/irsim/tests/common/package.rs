//! What a design hands over once every check has passed: `out/<design>`, with the GDSII,
//! the netlists, the constraints, the wires and delays, the reports and the proofs.
//!
//! The directory appears only at the end and in one piece. Each run gives the same bytes
//! in the files of `SHA256SUMS`: the dates in them are set to a fixed one. The reports
//! are not in that list, because they hold times and paths.

use super::tools::Tools;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Package<'a> {
    tools: &'a Tools,
    /// Where the files go before the end.
    staging: PathBuf,
    out: PathBuf,
}

/// Set the dates of a GDSII file to 1970. A record is its length, its type and its data,
/// and BGNLIB and BGNSTR hold two dates of six numbers.
fn without_dates(mut gds: Vec<u8>) -> Vec<u8> {
    const FIXED: [u8; 24] = [
        0x07, 0xB2, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0x07, 0xB2, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0,
    ];
    let (mut at, mut dates) = (0, 0);
    while at + 4 <= gds.len() {
        let length = usize::from(u16::from_be_bytes([gds[at], gds[at + 1]]));
        if length == 0 {
            break; // The padding after the last record.
        }
        if matches!(gds[at + 2..at + 4], [0x01 | 0x05, 0x02]) {
            gds[at + 4..at + 28].copy_from_slice(&FIXED);
            dates += 1;
        }
        at += length;
    }
    assert!(dates > 1, "no dates: is this a GDSII file?");
    gds
}

impl<'a> Package<'a> {
    /// The package of `design` in the directory `GDS_OUT`, or `None` if that is not set.
    /// The last one is removed, so that a run that fails does not leave it behind.
    pub fn begin(tools: &'a Tools, design: &str) -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("GDS_OUT")?);
        assert!(dir.is_absolute(), "GDS_OUT must be an absolute path");
        let (staging, out) = (tools.dir.join("package"), dir.join(design));
        for old in [&staging, &out] {
            if old.exists() {
                std::fs::remove_dir_all(old).expect("remove the last package");
            }
        }
        for sub in ["reports", "proof"] {
            std::fs::create_dir_all(staging.join(sub)).expect("make the directory");
        }
        Some(Package {
            tools,
            staging,
            out,
        })
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        std::fs::write(self.staging.join(name), text).expect("write the file");
    }

    pub fn copy(&self, from: &Path, name: &str) {
        let copied = std::fs::copy(from, self.staging.join(name));
        copied.unwrap_or_else(|e| panic!("{}: {e}", from.display()));
    }

    pub fn gds(&self, from: &Path, name: &str) {
        self.write(
            name,
            without_dates(std::fs::read(from).expect("the layout")),
        );
    }

    /// A text file without the line that has `date` in it.
    pub fn undated(&self, from: &Path, name: &str, date: &str) {
        let text = std::fs::read_to_string(from).expect("a result");
        let lines: Vec<&str> = text.lines().filter(|l| !l.contains(date)).collect();
        assert_eq!(lines.len() + 1, text.lines().count(), "{name}: dates");
        self.write(name, lines.join("\n") + "\n");
    }

    /// The last proof: the equations of the source and of a netlist, and what ABC says.
    pub fn proof(&self, name: &str) {
        let files = ["left", "right"].map(|side| {
            let to = match side {
                "left" => format!("proof/{name}-source.aig"),
                _ => format!("proof/{name}.aig"),
            };
            self.copy(&self.tools.dir.join(format!("{side}.aig")), &to);
            // ABC runs in the directory of the tools, and its log has these names.
            format!("package/{to}")
        });
        let command = format!("cec {} {}", files[0], files[1]);
        let text = self.tools.run(&self.tools.abc, &["-c"], &command);
        assert!(text.contains("Networks are equivalent"), "{name}:\n{text}");
        self.write(&format!("proof/{name}.log"), text);
    }

    /// Write the checksums, and move the package to its place.
    pub fn end(self) {
        let sums = Command::new("bash")
            .args(["-c", "sha256sum -- *.* proof/*.aig"])
            .env("LC_ALL", "C")
            .current_dir(&self.staging)
            .output()
            .expect("run sha256sum");
        assert!(sums.status.success(), "sha256sum failed");
        self.write("SHA256SUMS", sums.stdout);
        let parent = self.out.parent().expect("a parent");
        std::fs::create_dir_all(parent).expect("make the directory");
        // Not `rename`: the two can be on different disks.
        let moved = Command::new("mv")
            .arg(&self.staging)
            .arg(&self.out)
            .status();
        assert!(moved.expect("run mv").success(), "mv failed");
    }
}
