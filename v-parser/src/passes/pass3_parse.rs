//! Pass 3: parse every file, in parallel.
//!
//! Each file is its own compilation unit (IEEE 1800-2017 §3.12.1), so files
//! are independent and parse on separate threads. A task preprocesses and
//! parses its file, converts the concrete tree to the plain AST, and drops
//! the concrete tree: only plain data leaves the task. With `--single-unit`,
//! files are parsed in order and `` `define `` state carries from one file to
//! the next.

use crate::ast::FileAst;
use crate::passes::pass2_load::LoadedFile;
use crate::plan::{Diagnostic, FileId};
use crate::syntax::parse_file;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use sv_parser::{Define, DefineText};

/// One parsed compilation unit.
pub struct ParsedUnit {
    pub file_id: FileId,
    pub path: PathBuf,
    pub ast: FileAst,
}

pub struct Pass3Output {
    pub units: Vec<ParsedUnit>,
    pub diagnostics: Vec<Diagnostic>,
}

/// `+define+K=V` strings as `sv-parser` defines.
pub fn make_defines_map(defines: &[String]) -> HashMap<String, Option<Define>> {
    let mut map = HashMap::new();
    for def in defines {
        let (key, val) = match def.split_once('=') {
            Some((k, v)) => (k.trim(), Some(v.trim())),
            None => (def.trim(), None),
        };
        let text = val.map(|v| DefineText::new(v.to_string(), None));
        map.insert(
            key.to_string(),
            Some(Define::new(key.to_string(), Vec::new(), text)),
        );
    }
    map
}

pub fn run_pass3(
    files: &[LoadedFile],
    defines: &[String],
    incdirs: &[PathBuf],
    single_unit: bool,
) -> Pass3Output {
    let base = make_defines_map(defines);
    let results: Vec<(ParsedUnit, Vec<Diagnostic>)> = if single_unit {
        let mut cur = base;
        let mut out = Vec::with_capacity(files.len());
        for f in files {
            let p = parse_file(f.file_id, f.text, &f.path, &cur, incdirs);
            cur = p.defines;
            out.push((
                ParsedUnit {
                    file_id: f.file_id,
                    path: f.path.clone(),
                    ast: p.ast,
                },
                p.diagnostics,
            ));
        }
        out
    } else {
        files
            .par_iter()
            .map(|f| {
                let p = parse_file(f.file_id, f.text, &f.path, &base, incdirs);
                (
                    ParsedUnit {
                        file_id: f.file_id,
                        path: f.path.clone(),
                        ast: p.ast,
                    },
                    p.diagnostics,
                )
            })
            .collect()
    };
    let mut units = Vec::with_capacity(results.len());
    let mut diagnostics = Vec::new();
    for (u, d) in results {
        units.push(u);
        diagnostics.extend(d);
    }
    Pass3Output { units, diagnostics }
}
