//! Pass 4: resolve module definitions.
//!
//! Every definition goes into one table keyed by name. The answer depends
//! only on file priority (command-line order), never on thread timing:
//!
//! - two command-line files defining one module is an error, with both
//!   locations;
//! - a command-line file wins over a library file;
//! - between library files, the earlier one wins.

use crate::passes::pass2_load::LoadedFile;
use crate::passes::pass3_parse::ParsedUnit;
use crate::plan::{Diagnostic, FileId, SourceSpan};
use rustc_hash::FxHashMap;

/// Where a module is defined.
#[derive(Debug, Clone)]
pub struct ResolvedDef {
    pub name: String,
    /// Index of the unit in pass 3's list, and of the module in its AST.
    pub unit: usize,
    pub index: usize,
    pub file_id: FileId,
    pub priority: u32,
    pub is_library: bool,
    pub span: SourceSpan,
    pub instantiated_modules: Vec<String>,
}

pub struct Pass4Output {
    pub defs: FxHashMap<String, ResolvedDef>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn run_pass4(units: &[ParsedUnit], files: &[LoadedFile]) -> Pass4Output {
    let info: FxHashMap<FileId, (u32, bool)> = files
        .iter()
        .map(|f| (f.file_id, (f.priority, f.is_library)))
        .collect();
    let mut all = Vec::new();
    for (ui, u) in units.iter().enumerate() {
        let (priority, is_library) = info.get(&u.file_id).copied().unwrap_or((u32::MAX, true));
        for (mi, m) in u.ast.modules.iter().enumerate() {
            all.push(ResolvedDef {
                name: m.name.clone(),
                unit: ui,
                index: mi,
                file_id: u.file_id,
                priority,
                is_library,
                span: m.span,
                instantiated_modules: m.instantiated_modules(),
            });
        }
    }
    all.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.file_id.cmp(&b.file_id))
            .then(a.span.offset.cmp(&b.span.offset))
    });
    let mut defs: FxHashMap<String, ResolvedDef> = FxHashMap::default();
    let mut diagnostics = Vec::new();
    for d in all {
        match defs.get(&d.name) {
            None => {
                defs.insert(d.name.clone(), d);
            }
            Some(existing) => {
                if !d.is_library && !existing.is_library {
                    diagnostics.push(
                        Diagnostic::error(
                            100,
                            d.span,
                            format!("module '{}' is defined more than once", d.name),
                        )
                        .with_note(format!("first definition at line {}", existing.span.line)),
                    );
                } else if !d.is_library && existing.is_library {
                    defs.insert(d.name.clone(), d);
                }
                // Otherwise the earlier (higher-priority) definition stays.
            }
        }
    }
    Pass4Output { defs, diagnostics }
}
