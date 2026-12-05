//! Pass 5: choose the top module and find what it reaches.
//!
//! The walk follows instantiation edges from the top. A module that is not
//! defined is looked up in the `-y` library directories (`<name>.sv`, then
//! `<name>.v`), loaded, parsed and added, and the walk continues. Modules the
//! top does not reach are dropped. Recursive instantiation is FE605. A
//! module that is still missing is reported by elaboration (FE604), at the
//! instance.

use crate::passes::pass2_load::{LoadedFile, load_single_file};
use crate::passes::pass3_parse::{ParsedUnit, make_defines_map};
use crate::passes::pass4_resolve::ResolvedDef;
use crate::plan::{Diagnostic, FileId, SourceSpan};
use crate::syntax::parse_file;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::VecDeque;
use std::path::PathBuf;

pub struct Pass5Output {
    pub top: Option<String>,
    /// Reachable modules, in a deterministic order.
    pub live_modules: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct LibraryContext<'a> {
    pub lib_dirs: &'a [PathBuf],
    pub defines: &'a [String],
    pub incdirs: &'a [PathBuf],
}

pub fn run_pass5(
    defs: &mut FxHashMap<String, ResolvedDef>,
    top: Option<&str>,
    files: &mut Vec<LoadedFile>,
    units: &mut Vec<ParsedUnit>,
    lib: &LibraryContext<'_>,
) -> Pass5Output {
    let mut diagnostics = Vec::new();
    let top = match top {
        Some(t) => {
            if !defs.contains_key(t) {
                diagnostics.push(Diagnostic::error(
                    604,
                    SourceSpan::UNKNOWN,
                    format!("top module '{t}' is not defined"),
                ));
                return Pass5Output {
                    top: None,
                    live_modules: Vec::new(),
                    diagnostics,
                };
            }
            t.to_string()
        }
        None => {
            let instantiated: FxHashSet<&String> = defs
                .values()
                .filter(|d| !d.is_library)
                .flat_map(|d| d.instantiated_modules.iter())
                .collect();
            let mut roots: Vec<&ResolvedDef> = defs
                .values()
                .filter(|d| !d.is_library && !instantiated.contains(&d.name))
                .collect();
            roots.sort_by(|a, b| {
                a.priority
                    .cmp(&b.priority)
                    .then(a.span.offset.cmp(&b.span.offset))
            });
            match roots.as_slice() {
                [one] => one.name.clone(),
                [] => {
                    diagnostics.push(Diagnostic::error(
                        603,
                        SourceSpan::UNKNOWN,
                        "cannot choose a top module: every module is instantiated; use --top",
                    ));
                    return Pass5Output {
                        top: None,
                        live_modules: Vec::new(),
                        diagnostics,
                    };
                }
                many => {
                    let names: Vec<String> = many.iter().map(|d| format!("'{}'", d.name)).collect();
                    diagnostics.push(Diagnostic::error(
                        603,
                        many[1].span,
                        format!(
                            "cannot choose a top module: {}; use --top",
                            names.join(", ")
                        ),
                    ));
                    return Pass5Output {
                        top: None,
                        live_modules: Vec::new(),
                        diagnostics,
                    };
                }
            }
        }
    };

    // Reachability, loading library modules on demand.
    let base_defines = make_defines_map(lib.defines);
    let mut live = FxHashSet::default();
    let mut queue = VecDeque::from([top.clone()]);
    live.insert(top.clone());
    while let Some(m) = queue.pop_front() {
        let children = defs
            .get(&m)
            .map(|d| d.instantiated_modules.clone())
            .unwrap_or_default();
        for c in children {
            if !defs.contains_key(&c) {
                load_from_library(&c, defs, files, units, lib, &base_defines, &mut diagnostics);
            }
            if defs.contains_key(&c) && live.insert(c.clone()) {
                queue.push_back(c);
            }
        }
    }

    // Recursive instantiation (FE605): a cycle in the instantiation graph.
    let mut names: Vec<String> = live.iter().cloned().collect();
    names.sort();
    let mut color: FxHashMap<String, u8> = FxHashMap::default();
    let mut stack: Vec<(String, usize)> = vec![(top.clone(), 0)];
    color.insert(top.clone(), 1);
    'walk: while let Some((m, i)) = stack.last().cloned() {
        let children: Vec<String> = defs
            .get(&m)
            .map(|d| {
                d.instantiated_modules
                    .iter()
                    .filter(|c| defs.contains_key(*c))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if i < children.len() {
            stack.last_mut().expect("nonempty").1 += 1;
            let c = children[i].clone();
            match color.get(&c).copied().unwrap_or(0) {
                0 => {
                    color.insert(c.clone(), 1);
                    stack.push((c, 0));
                }
                1 => {
                    let pos = stack.iter().position(|(n, _)| *n == c).unwrap_or(0);
                    let mut path: Vec<String> =
                        stack[pos..].iter().map(|(n, _)| n.clone()).collect();
                    path.push(c.clone());
                    let span = defs.get(&c).map_or(SourceSpan::UNKNOWN, |d| d.span);
                    diagnostics.push(Diagnostic::error(
                        605,
                        span,
                        format!("module '{c}' instantiates itself ({})", path.join(" -> ")),
                    ));
                    break 'walk;
                }
                _ => {}
            }
        } else {
            color.insert(m, 2);
            stack.pop();
        }
    }

    let mut live_modules: Vec<String> = live.into_iter().collect();
    live_modules.sort_by(|a, b| {
        let (da, db) = (&defs[a], &defs[b]);
        da.priority
            .cmp(&db.priority)
            .then(da.span.offset.cmp(&db.span.offset))
            .then(a.cmp(b))
    });
    Pass5Output {
        top: Some(top),
        live_modules,
        diagnostics,
    }
}

fn load_from_library(
    name: &str,
    defs: &mut FxHashMap<String, ResolvedDef>,
    files: &mut Vec<LoadedFile>,
    units: &mut Vec<ParsedUnit>,
    lib: &LibraryContext<'_>,
    defines: &std::collections::HashMap<String, Option<sv_parser::Define>>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for dir in lib.lib_dirs {
        for ext in ["sv", "v"] {
            let path = dir.join(format!("{name}.{ext}"));
            if !path.is_file() {
                continue;
            }
            let Ok(text) = load_single_file(&path) else {
                continue;
            };
            let file_id = FileId(files.len() as u32);
            files.push(LoadedFile {
                file_id,
                path: path.clone(),
                text,
                priority: u32::MAX - 1,
                is_library: true,
            });
            let parsed = parse_file(file_id, text, &path, defines, lib.incdirs);
            diagnostics.extend(parsed.diagnostics);
            let unit = units.len();
            for (index, m) in parsed.ast.modules.iter().enumerate() {
                defs.entry(m.name.clone()).or_insert_with(|| ResolvedDef {
                    name: m.name.clone(),
                    unit,
                    index,
                    file_id,
                    priority: u32::MAX - 1,
                    is_library: true,
                    span: m.span,
                    instantiated_modules: m.instantiated_modules(),
                });
            }
            units.push(ParsedUnit {
                file_id,
                path,
                ast: parsed.ast,
            });
            return;
        }
    }
}
