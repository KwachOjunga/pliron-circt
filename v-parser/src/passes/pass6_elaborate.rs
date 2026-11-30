//! Pass 6: elaborate every specialization, in parallel waves.
//!
//! Wave 0 is the top module with its default parameters. Elaborating a wave
//! yields the child specializations it instantiates, keyed by
//! (module, parameter values); keys not seen before form the next wave. Each
//! specialization is elaborated once, on its own thread, with no shared
//! mutable state. Results are merged in key-index order, so the outcome does
//! not depend on thread count.

use crate::ast::Module;
use crate::elab::{ConstVal, Elaborated, ModuleLookup, SyncReset, elaborate};
use crate::graph::Spec;
use crate::link::Design;
use crate::passes::pass3_parse::ParsedUnit;
use crate::passes::pass4_resolve::ResolvedDef;
use crate::plan::Diagnostic;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

struct Modules<'a> {
    defs: &'a FxHashMap<String, ResolvedDef>,
    units: &'a [ParsedUnit],
}

impl ModuleLookup for Modules<'_> {
    fn module(&self, name: &str) -> Option<&Module> {
        let d = self.defs.get(name)?;
        self.units.get(d.unit)?.ast.modules.get(d.index)
    }
}

/// A specialization to elaborate: its index, module and parameter overrides.
type Request = (usize, String, Vec<(String, ConstVal)>);

pub struct Pass6Output {
    pub design: Option<Design>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn run_pass6(
    top: &str,
    defs: &FxHashMap<String, ResolvedDef>,
    units: &[ParsedUnit],
    sync_reset: Option<&SyncReset>,
) -> Pass6Output {
    let lookup = Modules { defs, units };
    let mut diagnostics = Vec::new();
    let Some(_) = lookup.module(top) else {
        return Pass6Output {
            design: None,
            diagnostics,
        };
    };
    let mut keys: FxHashMap<String, usize> = FxHashMap::default();
    let mut specs: Vec<Option<Spec>> = vec![None];
    keys.insert(crate::elab::spec_key(top, &[]), 0);
    let mut wave: Vec<Request> = vec![(0, top.to_string(), Vec::new())];
    while !wave.is_empty() {
        let results: Vec<(usize, Elaborated)> = wave
            .par_iter()
            .filter_map(|(idx, name, ov)| {
                let m = lookup.module(name)?;
                let sr = if *idx == 0 { sync_reset } else { None };
                Some((*idx, elaborate(m, ov, &lookup, sr)))
            })
            .collect();
        let mut next = Vec::new();
        for (idx, mut r) in results {
            diagnostics.append(&mut r.diagnostics);
            for inst in &mut r.spec.insts {
                let req = &r.children[inst.spec];
                let id = match keys.get(&req.key) {
                    Some(id) => *id,
                    None => {
                        let id = specs.len();
                        specs.push(None);
                        keys.insert(req.key.clone(), id);
                        next.push((id, req.module.clone(), req.overrides.clone()));
                        id
                    }
                };
                inst.spec = id;
            }
            specs[idx] = Some(r.spec);
        }
        wave = next;
    }
    if specs.iter().any(|s| s.is_none()) {
        return Pass6Output {
            design: None,
            diagnostics,
        };
    }
    Pass6Output {
        design: Some(Design {
            specs: specs.into_iter().map(|s| s.expect("elaborated")).collect(),
            top: 0,
        }),
        diagnostics,
    }
}
