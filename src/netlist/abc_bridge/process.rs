//! Running ABC.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
};

use thiserror::Error;

/// Which ABC to run, and on which library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abc {
    /// The program, `abc` or `yosys-abc`. A name without a directory is
    /// searched for in `PATH`.
    pub program: PathBuf,
    /// The Liberty file, whose areas and delays guide the choice of cells. It
    /// should be one that the `netlist.library` was read from.
    pub liberty: PathBuf,
}

/// Why ABC did not map a graph.
#[derive(Debug, Error)]
pub(super) enum AbcError {
    #[error("cannot {what}: {source}")]
    Io { what: String, source: io::Error },
    /// ABC ran, but wrote no result. Its exit code does not tell.
    #[error("ABC wrote no netlist. It said:\n{0}")]
    NoResult(String),
}

fn io_error(what: impl Into<String>) -> impl FnOnce(io::Error) -> AbcError {
    let what = what.into();
    |source| AbcError::Io { what, source }
}

const LIBERTY: &str = "cells.lib";
const GRAPH: &str = "graph.aig";
const MAPPED: &str = "mapped.blif";

impl Abc {
    /// Map `graph`, a file in the AIGER format, without the cells in
    /// `dont_use`. Returns the text of a BLIF file.
    pub(super) fn map(&self, graph: &[u8], dont_use: &[String]) -> Result<String, AbcError> {
        // ABC cannot read a path with a space, not even in quotes. So it runs
        // in a directory of its own, on files with fixed names.
        let dir = TempDir::new().map_err(io_error("create a temporary directory"))?;
        let file = |name: &str| dir.0.join(name);
        fs::copy(&self.liberty, file(LIBERTY))
            .map_err(io_error(format!("read {}", self.liberty.display())))?;
        fs::write(file(GRAPH), graph).map_err(io_error("write the graph"))?;

        let start = io_error(format!("run {}", self.program.display()));
        let out = match program_path(&self.program) {
            Ok(program) => Command::new(program)
                .arg("-c")
                .arg(script(dont_use))
                .current_dir(&dir.0)
                .output()
                .map_err(start)?,
            Err(e) => return Err(start(e)),
        };
        fs::read_to_string(file(MAPPED)).map_err(|_| {
            let text = [out.stdout, out.stderr].concat();
            AbcError::NoResult(String::from_utf8_lossy(&text).into_owned())
        })
    }
}

/// `program`, such that it does not depend on the current directory.
fn program_path(program: &Path) -> io::Result<OsString> {
    if program.components().count() > 1 {
        return std::path::absolute(program).map(Into::into);
    }
    Ok(program.into())
}

/// `dch` collects equivalent structures, from which `map` chooses for delay
/// first and then for area. `topo` puts each cell after those it reads.
fn script(dont_use: &[String]) -> String {
    let excluded: String = dont_use.iter().map(|c| format!("-X {c} ")).collect();
    format!(
        "read_lib {excluded}{LIBERTY}; read_aiger {GRAPH}; \
         strash; dch; map; topo; write_blif {MAPPED}"
    )
}

/// A new directory, which is removed with everything in it when this is
/// dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("pliron-circt-abc-{}-{number}", std::process::id());
            let path = std::env::temp_dir().join(name);
            // This fails if the directory exists, for example from a process
            // that was killed and had the same number.
            match fs::create_dir(&path) {
                Ok(()) => return Ok(TempDir(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // A directory that is left behind does no harm.
        let _ = fs::remove_dir_all(&self.0);
    }
}
