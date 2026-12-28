//! Cutting the combinational logic out of a module.

use std::collections::HashMap;

use pliron::{
    context::Context, op::Op, operation::Operation, result::Result, value::Value, verify_error,
};

use super::{cell::CellOp, tie::TieOp};
use crate::{
    comb::{CombFn, ExtractOp, eval::get_constant_value},
    hw::ModuleOp,
    synth::{
        Aig, AigLit, AigOutput, AigerError, AndInvOp, Form, forms::check_form_with,
        strict_aig::operands_first,
    },
};

/// What replaces a root of [`Cones`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Constant(bool),
    /// A net that exists already, because the root only passes it on.
    Net(Value),
    /// This output of the graph.
    Output(usize),
}

/// The `synth.and_inv` nodes of a module, as a graph without latches.
///
/// The graph is cut where the nodes meet anything else. A **leaf** is a bit
/// that a node reads from a port, a register, a cell or an instance, and is input `i<n>`
/// of the graph. A **root** is a node that anything else reads. So registers
/// stay in the module, with their clock and reset.
pub struct Cones {
    /// It has no latches.
    pub aig: Aig,
    /// The net of each input of the graph.
    pub leaves: Vec<Value>,
    /// Each root, with what replaces it.
    pub roots: Vec<(Value, Source)>,
    /// The value of each AND of the graph.
    pub ands: Vec<Value>,
    /// All the nodes, each after the ones that it reads. There are more than
    /// ANDs, as one with a single operand is only a literal.
    pub nodes: Vec<AndInvOp>,
}

impl Cones {
    /// Cut the nodes out of `module`, which must be a strict AIG. It may have
    /// cells and ties already, which stay as they are. This does not change the module.
    pub fn new(ctx: &Context, module: &ModuleOp) -> Result<Self> {
        cut(ctx, module)
    }
}

/// The name of input `index` of the graph.
pub(super) fn input_name(index: usize) -> String {
    format!("i{index}")
}

/// The name of output `index` of the graph.
pub(super) fn output_name(index: usize) -> String {
    format!("o{index}")
}

fn cut(ctx: &Context, module: &ModuleOp) -> Result<Cones> {
    let is_cell = |op| Operation::is_op::<CellOp>(op, ctx) || Operation::is_op::<TieOp>(op, ctx);
    check_form_with(ctx, module, Form::StrictAig, &is_cell)?;
    let loc = module.loc(ctx);
    let to_ir = |e: AigerError| verify_error!(loc.clone(), "AIGER: {}", e);
    let missing = || verify_error!(loc.clone(), "a node reads a value without a literal");
    let literal = |var| AigLit::new(var).ok_or_else(missing);

    let nodes = operands_first(ctx, module.get_body(ctx));
    let mut aig = Aig::default();
    let mut ands = Vec::new();
    let mut leaves = Vec::new();
    // The same bit may be extracted more than once.
    let mut bits: HashMap<(Value, usize), AigLit> = HashMap::new();
    let mut literals: HashMap<Value, AigLit> = HashMap::new();
    for (v, _) in nodes
        .iter()
        .map(|node| node.literals(ctx))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
    {
        if literals.contains_key(&v) || is_node(ctx, v) {
            continue;
        }
        let lit = if let Some(constant) = get_constant_value(ctx, v) {
            AigLit::constant(!constant.is_zero())
        } else if let Some(lit) = bits.get(&bit_read(ctx, v)) {
            *lit
        } else {
            let index = aig.inputs.len();
            let lit = literal(aig.input_var(index).map_err(to_ir)?)?;
            aig.inputs.push(Some(input_name(index)));
            leaves.push(v);
            bits.insert(bit_read(ctx, v), lit);
            lit
        };
        literals.insert(v, lit);
    }

    for node in &nodes {
        let mut operands = Vec::new();
        for (v, inverted) in node.literals(ctx)? {
            let lit = literals.get(&v).ok_or_else(missing)?;
            operands.push(lit.invert_if(inverted));
        }
        let lit = match operands.as_slice() {
            [a] => *a,
            [a, b] => {
                let var = aig.and_var(aig.ands.len()).map_err(to_ir)?;
                aig.ands.push([*a.max(b), *a.min(b)]);
                ands.push(node.result(ctx));
                literal(var)?
            }
            _ => return Err(missing()),
        };
        literals.insert(node.result(ctx), lit);
    }

    let mut roots = Vec::new();
    // Roots with the same literal share one output.
    let mut outputs: HashMap<AigLit, usize> = HashMap::new();
    for node in &nodes {
        let root = node.result(ctx);
        let users = root.uses(ctx).into_iter().map(|u| u.user_op());
        if users
            .into_iter()
            .all(|op| Operation::is_op::<AndInvOp>(op, ctx))
        {
            continue;
        }
        let lit = *literals.get(&root).ok_or_else(missing)?;
        let leaf = (lit.var() as usize)
            .checked_sub(1)
            .and_then(|index| leaves.get(index));
        let source = match leaf {
            _ if lit.var() == 0 => Source::Constant(lit.is_inverted()),
            Some(net) if !lit.is_inverted() => Source::Net(*net),
            _ => Source::Output(*outputs.entry(lit).or_insert_with(|| {
                let index = aig.outputs.len();
                let name = Some(output_name(index));
                aig.outputs.push(AigOutput { lit, name });
                index
            })),
        };
        roots.push((root, source));
    }
    Ok(Cones {
        aig,
        leaves,
        roots,
        ands,
        nodes,
    })
}

fn is_node(ctx: &Context, v: Value) -> bool {
    v.defining_op()
        .is_some_and(|op| Operation::is_op::<AndInvOp>(op, ctx))
}

/// The value that the single bit `v` is a part of, and its position there.
fn bit_read(ctx: &Context, v: Value) -> (Value, usize) {
    if let Some(op) = v.defining_op()
        && let Some(extract) = Operation::get_op::<ExtractOp>(op, ctx)
        && let Ok(CombFn::Extract { low_bit, .. }) = CombFn::decode(ctx, op)
    {
        return (extract.val(ctx), low_bit);
    }
    (v, 0)
}
