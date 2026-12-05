//! `v-parser`: import Verilog/SystemVerilog into `hw` / `comb` / `seq`.

use clap::Parser;
use pliron::{context::Context, op::Op, printable::Printable};
use std::path::PathBuf;
use std::process::ExitCode;
use v_parser::driver::{parse_design_config, run_pipeline};
use v_parser::link::DesignConfig;
use v_parser::passes::CmdOptions;

#[derive(Parser, Debug)]
#[command(
    name = "v-parser",
    version,
    about = "Import synthesizable Verilog/SystemVerilog into the hw, comb and seq dialects"
)]
struct CliArgs {
    /// Source files.
    #[arg(value_name = "FILE")]
    files: Vec<PathBuf>,
    /// File list (-f list).
    #[arg(short = 'f', long = "filelist", value_name = "FILE")]
    file_lists: Vec<PathBuf>,
    /// Library directory searched for undefined modules (-y dir).
    #[arg(short = 'y', value_name = "DIR")]
    lib_dirs: Vec<PathBuf>,
    /// Library file (-v file).
    #[arg(short = 'v', value_name = "FILE")]
    lib_files: Vec<PathBuf>,
    /// Include directory (+incdir+dir or -I dir).
    #[arg(short = 'I', long = "incdir", value_name = "DIR")]
    incdirs: Vec<PathBuf>,
    /// Macro definition (+define+K=V or -D K=V).
    #[arg(short = 'D', long = "define", value_name = "MACRO")]
    defines: Vec<String>,
    /// Top module.
    #[arg(long)]
    top: Option<String>,
    /// A design config.toml (top, clock, reset, reset_kind, reset_polarity).
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    /// The clock the design must have.
    #[arg(long)]
    clock: Option<String>,
    /// A reset port. With --reset-kind sync it becomes a declared
    /// synchronous reset.
    #[arg(long)]
    reset: Option<String>,
    /// sync or async.
    #[arg(long = "reset-kind")]
    reset_kind: Option<String>,
    /// active_high or active_low.
    #[arg(long = "reset-polarity")]
    reset_polarity: Option<String>,
    /// Worker threads (default: available cores, up to 32).
    #[arg(long)]
    threads: Option<usize>,
    /// Parse all files as one compilation unit (macros carry over).
    #[arg(long = "single-unit")]
    single_unit: bool,
    /// Keep the hierarchy: emit one hw.module per module (one per distinct
    /// parameter set), connected by hw.instance, instead of flattening
    /// everything into the top module.
    #[arg(long = "keep-hierarchy")]
    keep_hierarchy: bool,
    /// Print per-pass timings.
    #[arg(long)]
    perf: bool,
    /// Print pipeline statistics.
    #[arg(long)]
    stats: bool,
    /// Write the IR here instead of standard output.
    #[arg(short = 'o', long = "output", value_name = "OUT")]
    output: Option<PathBuf>,
    /// How to print the IR: `generic` (pliron's full syntax) or `compact`
    /// (one short line per op, for reading).
    #[arg(long, value_enum, default_value_t = Format::Generic)]
    format: Format,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Generic,
    Compact,
}

fn normalize_args() -> Vec<String> {
    let mut out = Vec::new();
    for arg in std::env::args() {
        if let Some(inc) = arg.strip_prefix("+incdir+") {
            for part in inc.split('+').filter(|p| !p.is_empty()) {
                out.push("-I".to_string());
                out.push(part.to_string());
            }
        } else if let Some(def) = arg.strip_prefix("+define+") {
            for d in def.split('+').filter(|p| !p.is_empty()) {
                out.push("-D".to_string());
                out.push(d.to_string());
            }
        } else {
            out.push(arg);
        }
    }
    out
}

fn main() -> ExitCode {
    let args = CliArgs::parse_from(normalize_args());
    let mut config = match &args.config {
        Some(p) => match std::fs::read_to_string(p)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_design_config(&t))
        {
            Ok(c) => c,
            Err(e) => {
                eprintln!("error: {}: {e}", p.display());
                return ExitCode::FAILURE;
            }
        },
        None => DesignConfig::default(),
    };
    if args.clock.is_some() {
        config.clock = args.clock.clone();
    }
    if args.reset.is_some() {
        config.reset = args.reset.clone();
    }
    match args.reset_kind.as_deref() {
        Some("sync") => config.reset_async = Some(false),
        Some("async") => config.reset_async = Some(true),
        Some(other) => {
            eprintln!("error: --reset-kind must be sync or async, not '{other}'");
            return ExitCode::FAILURE;
        }
        None => {}
    }
    match args.reset_polarity.as_deref() {
        Some("active_low") => config.reset_active_low = Some(true),
        Some("active_high") => config.reset_active_low = Some(false),
        Some(other) => {
            eprintln!("error: --reset-polarity must be active_high or active_low, not '{other}'");
            return ExitCode::FAILURE;
        }
        None => {}
    }
    let options = CmdOptions {
        files: args.files,
        file_lists: args.file_lists,
        incdirs: args.incdirs,
        defines: args.defines,
        lib_dirs: args.lib_dirs,
        lib_files: args.lib_files,
        top: args.top,
        threads: args
            .threads
            .unwrap_or_else(|| num_cpus::get().min(32))
            .max(1),
        single_unit: args.single_unit,
        keep_hierarchy: args.keep_hierarchy,
    };

    let mut ctx = Context::new();
    let res = run_pipeline(&mut ctx, &options, &config);
    eprint!("{}", res.render_diagnostics());

    if args.perf {
        let t = &res.timings;
        eprintln!("pass 1 command line : {:?}", t.cmdline);
        eprintln!("pass 2 load         : {:?}", t.load);
        eprintln!("pass 3 parse        : {:?}", t.parse);
        eprintln!("pass 4 resolve      : {:?}", t.resolve);
        eprintln!("pass 5 liveness     : {:?}", t.liveness);
        eprintln!("pass 6 elaborate    : {:?}", t.elaborate);
        eprintln!("pass 6b link        : {:?}", t.link);
        eprintln!("pass 7 emit         : {:?}", t.emit);
        eprintln!("pass 8 verify       : {:?}", t.verify);
        eprintln!("total               : {:?}", t.total);
    }
    if args.stats {
        let s = &res.stats;
        eprintln!("files loaded    : {}", s.files_loaded);
        eprintln!("definitions     : {}", s.definitions);
        eprintln!("live modules    : {}", s.live_modules);
        eprintln!("specializations : {}", s.specializations);
        eprintln!("flat variables  : {}", s.flat_vars);
        eprintln!("flat nodes      : {}", s.flat_nodes);
    }
    if res.modules.is_empty() {
        return ExitCode::FAILURE;
    }
    let text = match args.format {
        Format::Generic => res
            .modules
            .iter()
            .map(|m| format!("{}\n", m.get_operation().disp(&ctx)))
            .collect::<Vec<_>>()
            .join("\n"),
        Format::Compact => v_parser::print::render_compact_design(&ctx, &res.modules),
    };
    match &args.output {
        Some(p) => {
            if let Err(e) = std::fs::write(p, text) {
                eprintln!("error: cannot write '{}': {e}", p.display());
                return ExitCode::FAILURE;
            }
        }
        None => print!("{text}"),
    }
    if res.has_errors {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
