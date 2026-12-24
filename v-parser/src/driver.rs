//! The front-end pipeline, built the way the mold linker is built.
//!
//! mold is fast because most of its work is a small number of flat passes
//! over independent items, each pass either embarrassingly parallel or a
//! cheap serial merge with a deterministic order. Verilog import has the same
//! shape:
//!
//! | Pass | Work | Parallel over |
//! |---|---|---|
//! | 1 command line | expand `-f` lists, assign file priorities | serial, cheap |
//! | 2 load | read every file, leak it to `'static` | serial (I/O bound) |
//! | 3 parse | preprocess, parse, convert to the plain AST | files |
//! | 4 resolve | one definition table; priority decides collisions | serial merge |
//! | 5 liveness | walk from the top, load `-y` libraries on demand | serial, cheap |
//! | 6 elaborate | each module specialization into a dataflow plan | specializations, in waves |
//! | 6b link | signal kinds, design checks, flatten | serial |
//! | 7 emit | the flat plan into one pliron `Context` | serial (one writer) |
//! | 8 verify | dialect verifiers, sort diagnostics | serial |
//!
//! The parallel passes never touch `Context` (it has one writer), never share
//! mutable state, and produce plain data, so pass 7 is a direct translation
//! and every decision is testable without a `Context`. Diagnostics are sorted
//! by file and offset, so the output does not depend on the thread count.
//!
//! The pipeline stops after the first pass that reports an error, so later
//! passes never report consequences of an earlier problem.

use crate::elab::SyncReset;
use crate::graph::Spec;
use crate::link::{DesignConfig, check_comb_loops, flatten, link};
use crate::passes::*;
use crate::plan::{Diagnostic, FileId, SourceSpan};
use pliron::context::Context;
use pliron_circt::hw::ModuleOp;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct DriverTimings {
    pub cmdline: Duration,
    pub load: Duration,
    pub parse: Duration,
    pub resolve: Duration,
    pub liveness: Duration,
    pub elaborate: Duration,
    pub link: Duration,
    pub emit: Duration,
    pub verify: Duration,
    pub total: Duration,
}

#[derive(Debug, Clone, Default)]
pub struct DriverStats {
    pub files_loaded: usize,
    pub definitions: usize,
    pub live_modules: usize,
    pub specializations: usize,
    pub flat_vars: usize,
    pub flat_nodes: usize,
}

pub struct DriverResult {
    /// The imported top module, when there are no errors.
    pub module: Option<ModuleOp>,
    /// Every emitted module, children before parents (the top is last). With
    /// the default flattening this is just the top; with `keep_hierarchy`,
    /// one module per elaborated module specialization.
    pub modules: Vec<ModuleOp>,
    /// The flat elaborated design, before emission.
    pub flat: Option<Spec>,
    pub diagnostics: Vec<Diagnostic>,
    pub files: Vec<(FileId, PathBuf)>,
    pub timings: DriverTimings,
    pub stats: DriverStats,
    pub has_errors: bool,
}

impl DriverResult {
    /// Every diagnostic, rendered.
    pub fn render_diagnostics(&self) -> String {
        let name = |id: FileId| {
            self.files
                .iter()
                .find(|(f, _)| *f == id)
                .map_or_else(|| format!("{id}"), |(_, p)| p.display().to_string())
        };
        self.diagnostics.iter().map(|d| d.render(&name)).collect()
    }

    /// Codes of the errors, in order, as `FE<nnn>` strings.
    pub fn error_codes(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code.to_string())
            .collect()
    }
}

/// Run the pipeline on files from the command line.
pub fn run_pipeline(
    ctx: &mut Context,
    options: &CmdOptions,
    config: &DesignConfig,
) -> DriverResult {
    let mode = if options.keep_hierarchy {
        Emit::Hierarchical
    } else {
        Emit::Flat
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(options.threads.max(1))
        .build();
    match pool {
        Ok(pool) => pool.install(|| run(ctx, Input::Options(options), config, mode)),
        Err(_) => run(ctx, Input::Options(options), config, mode),
    }
}

/// Run the pipeline on in-memory sources `(name, text)`.
pub fn compile_sources(
    ctx: &mut Context,
    sources: &[(&str, &str)],
    config: &DesignConfig,
) -> DriverResult {
    run(ctx, Input::Sources(sources), config, Emit::Flat)
}

/// Like [`compile_sources`], but keep the hierarchy: one `hw.module` per
/// elaborated module specialization, connected by `hw.instance`.
pub fn compile_sources_hierarchical(
    ctx: &mut Context,
    sources: &[(&str, &str)],
    config: &DesignConfig,
) -> DriverResult {
    run(ctx, Input::Sources(sources), config, Emit::Hierarchical)
}

/// Run passes 1–6b on in-memory sources, without a `Context`: the flat plan
/// and the diagnostics.
pub fn elaborate_sources(sources: &[(&str, &str)], config: &DesignConfig) -> DriverResult {
    let mut ctx = Context::new();
    run(&mut ctx, Input::Sources(sources), config, Emit::None)
}

enum Input<'a> {
    Options(&'a CmdOptions),
    Sources(&'a [(&'a str, &'a str)]),
}

/// What pass 7 emits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Emit {
    /// Stop after pass 6b.
    None,
    /// One flattened `hw.module`.
    Flat,
    /// One `hw.module` per specialization, with `hw.instance`.
    Hierarchical,
}

fn run(ctx: &mut Context, input: Input<'_>, config: &DesignConfig, emit: Emit) -> DriverResult {
    let start = Instant::now();
    let mut t = DriverTimings::default();
    let mut stats = DriverStats::default();
    let mut diags: Vec<Diagnostic> = Vec::new();
    let result = |diags: Vec<Diagnostic>,
                  files: &[LoadedFile],
                  t: DriverTimings,
                  stats: DriverStats,
                  flat: Option<Spec>,
                  modules: Vec<ModuleOp>| {
        let mut diags = diags;
        diags.sort();
        diags.dedup();
        let has_errors = diags.iter().any(|d| d.is_error());
        DriverResult {
            module: modules.last().copied(),
            modules,
            flat,
            has_errors,
            diagnostics: diags,
            files: files.iter().map(|f| (f.file_id, f.path.clone())).collect(),
            timings: t,
            stats,
        }
    };

    // Passes 1 and 2.
    let p0 = Instant::now();
    let (p1, mut files) = match input {
        Input::Options(o) => {
            let p1 = match run_pass1(o) {
                Ok(p) => p,
                Err(e) => {
                    diags.push(Diagnostic::error(
                        1,
                        SourceSpan::UNKNOWN,
                        format!("file list: {e}"),
                    ));
                    return result(diags, &[], t, stats, None, Vec::new());
                }
            };
            t.cmdline = p0.elapsed();
            let p = Instant::now();
            let p2 = run_pass2(&p1.file_entries);
            t.load = p.elapsed();
            diags.extend(p2.diagnostics);
            (p1, p2.files)
        }
        Input::Sources(srcs) => {
            let files = srcs
                .iter()
                .enumerate()
                .map(|(i, (name, text))| load_in_memory_str(text, name, FileId(i as u32), i as u32))
                .collect();
            (Pass1Output::default(), files)
        }
    };
    stats.files_loaded = files.len();
    if diags.iter().any(|d| d.is_error()) {
        return result(diags, &files, t, stats, None, Vec::new());
    }

    // Pass 3.
    let p = Instant::now();
    let p3 = run_pass3(&files, &p1.defines, &p1.incdirs, p1.single_unit);
    t.parse = p.elapsed();
    diags.extend(p3.diagnostics);
    let mut units = p3.units;

    // Pass 4.
    let p = Instant::now();
    let p4 = run_pass4(&units, &files);
    t.resolve = p.elapsed();
    diags.extend(p4.diagnostics);
    let mut defs = p4.defs;
    stats.definitions = defs.len();
    if diags.iter().any(|d| d.is_error()) {
        return result(diags, &files, t, stats, None, Vec::new());
    }

    // Pass 5.
    let p = Instant::now();
    let top = p1.top.clone().or_else(|| config.top.clone());
    let lib = LibraryContext {
        lib_dirs: &p1.lib_dirs,
        defines: &p1.defines,
        incdirs: &p1.incdirs,
    };
    let p5 = run_pass5(&mut defs, top.as_deref(), &mut files, &mut units, &lib);
    t.liveness = p.elapsed();
    diags.extend(p5.diagnostics);
    stats.live_modules = p5.live_modules.len();
    let Some(top) = p5.top else {
        return result(diags, &files, t, stats, None, Vec::new());
    };
    if diags.iter().any(|d| d.is_error()) {
        return result(diags, &files, t, stats, None, Vec::new());
    }

    // Pass 6.
    let p = Instant::now();
    let sync_reset = match (&config.reset, config.reset_async) {
        (Some(port), Some(false)) => Some(SyncReset {
            port: port.clone(),
            active_low: config.reset_active_low.unwrap_or(false),
        }),
        _ => None,
    };
    let p6 = run_pass6(&top, &defs, &units, sync_reset.as_ref());
    t.elaborate = p.elapsed();
    diags.extend(p6.diagnostics);
    let Some(mut design) = p6.design else {
        return result(diags, &files, t, stats, None, Vec::new());
    };
    stats.specializations = design.specs.len();
    if diags.iter().any(|d| d.is_error()) {
        return result(diags, &files, t, stats, None, Vec::new());
    }

    // Pass 6b.
    let p = Instant::now();
    diags.extend(link(&mut design, config));
    if diags.iter().any(|d| d.is_error()) {
        t.link = p.elapsed();
        return result(diags, &files, t, stats, None, Vec::new());
    }
    let flat = flatten(&design);
    diags.extend(check_comb_loops(&flat));
    t.link = p.elapsed();
    stats.flat_vars = flat.vars.len();
    stats.flat_nodes = flat.graph.nodes.len();
    if diags.iter().any(|d| d.is_error()) || emit == Emit::None {
        t.total = start.elapsed();
        return result(diags, &files, t, stats, Some(flat), Vec::new());
    }

    // Pass 7.
    let p = Instant::now();
    let (modules, errors) = if emit == Emit::Hierarchical {
        let p7 = run_pass7_hierarchical(ctx, &design);
        (p7.modules, p7.errors)
    } else {
        let p7 = run_pass7(ctx, &flat);
        (p7.module.into_iter().collect(), p7.errors)
    };
    t.emit = p.elapsed();
    for e in errors {
        diags.push(Diagnostic::error(
            3,
            SourceSpan::UNKNOWN,
            format!("internal emitter error: {e}"),
        ));
    }

    // Pass 8.
    let p = Instant::now();
    let p8 = run_pass8(ctx, &modules, diags);
    t.verify = p.elapsed();
    t.total = start.elapsed();
    let modules = if p8.has_errors { Vec::new() } else { modules };
    result(p8.diagnostics, &files, t, stats, Some(flat), modules)
}

/// Read the keys this front-end uses from a design's `config.toml`
/// (`top`, `clock`, `reset`, `reset_kind`, `reset_polarity`). Other keys are
/// ignored. The format is the flat `key = "value"` subset of TOML that
/// `designs/R*/config.toml` uses.
pub fn parse_design_config(text: &str) -> Result<DesignConfig, String> {
    let mut c = DesignConfig::default();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("line {}: expected key = value", n + 1));
        };
        let k = k.trim();
        let v = v.trim();
        let s = v.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        match (k, s) {
            ("top", Some(s)) => c.top = Some(s.to_string()),
            ("clock", Some(s)) => c.clock = Some(s.to_string()),
            ("clock_period_ns", _) => {
                c.clock_period_ps = Some(picoseconds(v).ok_or_else(|| {
                    format!(
                        "line {}: clock_period_ns must be a number above 0 with at most three decimals",
                        n + 1
                    )
                })?)
            }
            ("reset", Some(s)) => c.reset = Some(s.to_string()),
            ("reset_kind", Some(s)) => {
                c.reset_async = Some(match s {
                    "async" => true,
                    "sync" => false,
                    _ => {
                        return Err(format!(
                            "line {}: reset_kind must be \"sync\" or \"async\"",
                            n + 1
                        ));
                    }
                })
            }
            ("reset_polarity", Some(s)) => {
                c.reset_active_low = Some(match s {
                    "active_low" => true,
                    "active_high" => false,
                    _ => {
                        return Err(format!(
                            "line {}: reset_polarity must be \"active_high\" or \"active_low\"",
                            n + 1
                        ));
                    }
                })
            }
            _ => {}
        }
    }
    Ok(c)
}

/// A decimal number of nanoseconds in picoseconds, exactly.
fn picoseconds(ns: &str) -> Option<u64> {
    let (whole, part) = ns.split_once('.').unwrap_or((ns, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(part) || part.len() > 3 {
        return None;
    }
    let part: u64 = format!("{part:0<3}").parse().ok()?;
    let ps = whole.parse::<u64>().ok()?.checked_mul(1000)?;
    ps.checked_add(part).filter(|ps| *ps > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_period_is_read_exactly() {
        let period = |text: &str| {
            parse_design_config(&format!("clock_period_ns = {text}")).map(|c| c.clock_period_ps)
        };
        assert_eq!(period("10.0"), Ok(Some(10_000)));
        assert_eq!(period("1.1 # fast"), Ok(Some(1_100)));
        assert_eq!(period("0.005"), Ok(Some(5)));
        assert_eq!(period("20"), Ok(Some(20_000)));
        for wrong in [
            "0",
            "0.0",
            "-1",
            "1.0005",
            "1e3",
            "\"10\"",
            ".5",
            "5.",
            "",
            "99999999999999999999",
        ] {
            assert!(period(wrong).is_err(), "{wrong}");
        }
        assert_eq!(parse_design_config("").unwrap().clock_period_ps, None);
    }
}
