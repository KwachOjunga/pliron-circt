//! Prints one small design at each stage of the compiler. The listings in
//! `pliron-circt-book` are the output of this program, so they stay true:
//! `pliron-circt-book/listings.sh` writes them again.
//!
//! ```text
//! cargo run -p irsim --example stages -- <file.sv> <directory>
//! cargo run -p irsim --example stages -- --sizes <file> <R1 directory>...
//! ```

use std::{collections::HashMap, fmt::Write as _, path::Path};

use irsim::sim::Sim;
use pliron::{
    basic_block::BasicBlock,
    builtin::types::IntegerType,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::{Op, verify_op},
    operation::Operation,
    printable::Printable,
    r#type::Typed,
    value::Value,
};
use pliron_circt::{
    hw::{ConstantOp, ModuleOp},
    synth::{
        Adder, AndInvOp, Flatten, InitialState, LowerOptions, Multiplier, canonicalize_and_inv,
        lower_comb, lower_memories, lower_to_strict_aig, module_to_aig, remove_wires,
    },
};
use v_parser::{
    driver::{compile_sources, parse_design_config},
    link::DesignConfig,
    print::render_compact,
};

const SMALL: LowerOptions = LowerOptions {
    adder: Adder::RippleCarry,
    multiplier: Multiplier::Array,
};
const FAST: LowerOptions = LowerOptions {
    adder: Adder::KoggeStone,
    multiplier: Multiplier::Wallace,
};

/// Import a design into a new context.
fn import(sources: &[(String, String)], config: &DesignConfig) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let texts: Vec<(&str, &str)> = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let result = compile_sources(&mut ctx, &texts, config);
    let module = result.module.unwrap_or_else(|| {
        panic!("{}", result.render_diagnostics());
    });
    (ctx, module)
}

/// The passes from `comb` to a strict AIG.
fn to_synth(ctx: &mut Context, body: Ptr<BasicBlock>, options: LowerOptions) {
    remove_wires(ctx, body).expect("remove wires");
    lower_memories(ctx, body).expect("lower memories");
    // The logic of an operation may contain other operations to lower.
    while lower_comb(ctx, body, options).expect("lower comb") > 0 {}
    canonicalize_and_inv(ctx, body, Flatten::Yes).expect("canonicalize");
}

/// One short line for each op, with `~` for an inverted operand.
fn short(ctx: &Context, body: Ptr<BasicBlock>) -> String {
    let mut names: HashMap<Value, String> = HashMap::new();
    for arg in body.deref(ctx).arguments() {
        let name = arg.given_name(ctx).map(|n| n.to_string());
        names.insert(arg, name.unwrap_or_else(|| "?".into()));
    }
    let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
    let mut next = 0;
    for op in &ops {
        if let Some(c) = Operation::get_op::<ConstantOp>(*op, ctx) {
            let value = c.get_attr_value(ctx).expect("a value").value();
            let width = width(ctx, c.result(ctx));
            names.insert(c.result(ctx), format!("{width}'d{}", value.to_u64()));
            continue;
        }
        for result in op.deref(ctx).results() {
            let name = result.given_name(ctx).map(|n| n.to_string());
            let name = name.unwrap_or_else(|| {
                next += 1;
                format!("%{next}")
            });
            names.insert(result, name);
        }
    }
    let mut text = String::new();
    for op in ops {
        if Operation::is_op::<ConstantOp>(op, ctx) {
            continue;
        }
        let node = Operation::get_op::<AndInvOp>(op, ctx);
        let operands: Vec<String> = match &node {
            Some(node) => node
                .literals(ctx)
                .expect("literals")
                .iter()
                .map(|(v, inverted)| format!("{}{}", if *inverted { "~" } else { "" }, names[v]))
                .collect(),
            None => op
                .deref(ctx)
                .operands()
                .map(|v| names[&v].clone())
                .collect(),
        };
        let results: Vec<String> = op
            .deref(ctx)
            .results()
            .map(|r| format!("{}: i{}", names[&r], width(ctx, r)))
            .collect();
        let id = Operation::get_opid(op, ctx).to_string();
        let low = Operation::get_op::<pliron_circt::comb::ExtractOp>(op, ctx).map(|e| {
            let low = e.get_attr_extract_low_bit(ctx).expect("a low bit").value();
            format!(" from bit {}", low.to_u64())
        });
        let left = if results.is_empty() {
            String::new()
        } else {
            format!("{} = ", results.join(", "))
        };
        let low = low.unwrap_or_default();
        writeln!(text, "{left}{id} {}{low}", operands.join(", ")).expect("write");
    }
    text
}

fn width(ctx: &Context, v: Value) -> u32 {
    let ty = v.get_type(ctx).deref(ctx);
    ty.downcast_ref::<IntegerType>().map_or(1, |t| t.width())
}

/// The number of AND nodes, and the most of them on one path.
fn size(ctx: &Context, body: Ptr<BasicBlock>) -> (usize, usize, usize) {
    fn depth(ctx: &Context, v: Value, seen: &mut HashMap<Value, usize>) -> usize {
        if let Some(d) = seen.get(&v) {
            return *d;
        }
        let Some(op) = v.defining_op() else { return 0 };
        let id = Operation::get_opid(op, ctx).to_string();
        if id.starts_with("seq.") {
            return 0;
        }
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let below = operands.iter().map(|o| depth(ctx, *o, seen)).max();
        let own = usize::from(id == "synth.and_inv" && operands.len() == 2);
        let d = below.unwrap_or(0) + own;
        seen.insert(v, d);
        d
    }
    let (mut ands, mut deepest, mut bits) = (0, 0, 0);
    let mut seen = HashMap::new();
    for op in body.deref(ctx).iter(ctx) {
        let id = Operation::get_opid(op, ctx).to_string();
        if id == "synth.and_inv" && op.deref(ctx).get_num_operands() == 2 {
            ands += 1;
        }
        if id.starts_with("seq.") {
            for r in op.deref(ctx).results() {
                bits += width(ctx, r) as usize;
            }
        }
        for v in op.deref(ctx).operands() {
            deepest = deepest.max(depth(ctx, v, &mut seen));
        }
    }
    (ands, deepest, bits)
}

fn stages(file: &str, out: &Path) {
    let text = std::fs::read_to_string(file).expect("read the source");
    let sources = [("counter.sv".to_string(), text)];
    let config = DesignConfig {
        reset: Some("rst".into()),
        reset_async: Some(false),
        ..DesignConfig::default()
    };
    let save = |name: &str, text: &str| {
        std::fs::write(out.join(name), format!("{}\n", text.trim_end())).expect("write");
    };
    let (mut ctx, module) = import(&sources, &config);
    let ctx = &mut ctx;
    save("1-import.txt", &render_compact(ctx, &module));
    save(
        "1-import-full.txt",
        &module.get_operation().disp(ctx).to_string(),
    );

    // Run the design as the simulator sees it.
    let mut sim = Sim::new(ctx, &[module], "counter").expect("a simulator");
    let mut table = String::from("cycle  rst en | count wrap\n");
    for cycle in 0..20_u64 {
        let rst = u64::from(cycle == 0);
        let en = u64::from(cycle != 3);
        sim.set_u64("rst", rst).expect("rst");
        sim.set_u64("en", en).expect("en");
        let show = |w: irsim::word::Word| {
            if w.is_known() {
                w.bits().to_u64().to_string()
            } else {
                "?".into()
            }
        };
        let count = show(sim.get("count").expect("count"));
        let wrap = show(sim.get("wrap").expect("wrap"));
        writeln!(table, "{cycle:>5}  {rst:>3} {en:>2} | {count:>5} {wrap:>4}").expect("write");
        sim.tick().expect("tick");
    }
    save("2-simulation.txt", &table);

    let body = module.get_body(ctx);
    to_synth(ctx, body, SMALL);
    save("3-synth.txt", &short(ctx, body));
    lower_to_strict_aig(ctx, body).expect("strict AIG");
    verify_op(&module, ctx).expect("valid");
    save("4-strict-aig.txt", &short(ctx, body));
    let (ands, depth, bits) = size(ctx, body);
    save(
        "4-size.txt",
        &format!("AND nodes: {ands}\ndepth: {depth}\nregister bits: {bits}"),
    );
    let aig = module_to_aig(ctx, &module, InitialState::Unknown).expect("AIGER");
    let bytes = aig.write().expect("AIGER bytes");
    let header: String = bytes
        .iter()
        .take_while(|b| **b != b'\n')
        .map(|b| *b as char)
        .collect();
    save("5-aiger-header.txt", &header);
    std::fs::write(out.join("counter.aig"), bytes).expect("write");
}

fn sizes(out: &str, designs: &[String]) {
    let mut table = String::from(
        "| Design | Register bits | AND nodes, smallest | Depth, smallest | AND nodes, fastest | Depth, fastest |\n|---|---:|---:|---:|---:|---:|\n",
    );
    for design in designs {
        let dir = Path::new(design);
        let name = dir
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let mut files: Vec<_> = std::fs::read_dir(dir.join("rtl"))
            .expect("rtl")
            .map(|e| e.expect("entry").path())
            .collect();
        files.sort();
        let sources: Vec<(String, String)> = files
            .iter()
            .map(|p| {
                (
                    p.display().to_string(),
                    std::fs::read_to_string(p).expect("read"),
                )
            })
            .collect();
        let text = std::fs::read_to_string(dir.join("config.toml")).expect("config");
        let mut config = parse_design_config(&text).expect("a valid config");
        if matches!(name.as_str(), "R3" | "R5") {
            // Decision D1: their reset is ordinary logic (docs/frontend_subset.md).
            config.reset = None;
            config.reset_async = None;
            config.reset_active_low = None;
        }
        let mut row = vec![];
        for options in [SMALL, FAST] {
            let (mut ctx, module) = import(&sources, &config);
            let body = module.get_body(&ctx);
            to_synth(&mut ctx, body, options);
            lower_to_strict_aig(&mut ctx, body).expect("strict AIG");
            row.push(size(&ctx, body));
        }
        let (small, fast) = (row[0], row[1]);
        writeln!(
            table,
            "| {name} | {} | {} | {} | {} | {} |",
            small.2, small.0, small.1, fast.0, fast.1
        )
        .expect("write");
    }
    std::fs::write(out, table).expect("write");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, out, designs @ ..] if flag == "--sizes" => sizes(out, designs),
        [file, out] => stages(file, Path::new(out)),
        _ => {
            eprintln!("usage: stages <file.sv> <directory> | stages --sizes <file> <design>...");
            std::process::exit(2);
        }
    }
}
