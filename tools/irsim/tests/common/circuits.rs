//! The benchmarks of technology mapping (`make benchmarks`).

use pliron_circt::synth::{Aig, AigView};
use std::path::{Path, PathBuf};

pub struct Circuit {
    pub name: String,
    pub aig: Aig,
}

impl Circuit {
    pub fn levels(&self) -> u32 {
        AigView::new(&self.aig).expect("a graph").depth()
    }
}

/// The circuits in a directory of `make benchmarks`.
pub fn files(dir: &Path) -> Vec<Circuit> {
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
