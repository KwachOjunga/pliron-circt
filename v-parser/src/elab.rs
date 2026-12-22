//! Elaboration of one module specialization (pass 6).
//!
//! Input: a module's AST and constant values for the parameters an instance
//! overrides. Output: a [`Spec`] (see [`crate::graph`]) and the child
//! specializations it instantiates. Each call is independent, so pass 6 runs
//! them in parallel.
//!
//! This is where the semantic rules of `docs/frontend_subset.md` live:
//! parameters and generate blocks, the IEEE 1800-2017 sizing and signedness
//! rules (§11.6, §11.8), the 4-state policy, process lowering with latch
//! checks, reset extraction and memory import.

use crate::ast::*;
use crate::graph::*;
use crate::plan::{Diagnostic, SourceSpan as Span};
use pliron::utils::apint::APInt;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Upper bound on generate-loop iterations (FE602).
pub const GEN_LOOP_LIMIT: u64 = 65_536;

/// A constant with its expression type.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstVal {
    pub value: APInt,
    pub signed: bool,
}

impl ConstVal {
    pub fn width(&self) -> u32 {
        self.value.bw() as u32
    }
    pub fn key(&self) -> String {
        format!(
            "{}'{}{}",
            self.width(),
            if self.signed { "s" } else { "" },
            self.value.to_string_unsigned(16)
        )
    }
}

/// A declared synchronous reset, from the design config or command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReset {
    pub port: String,
    pub active_low: bool,
}

/// What the elaborator needs to know about the other modules: their ASTs,
/// for child port widths.
pub trait ModuleLookup: Sync {
    fn module(&self, name: &str) -> Option<&Module>;
}

/// A child specialization requested by an instance.
#[derive(Debug, Clone)]
pub struct ChildRequest {
    pub module: String,
    pub overrides: Vec<(String, ConstVal)>,
    pub key: String,
}

/// The canonical key of a specialization.
pub fn spec_key(module: &str, overrides: &[(String, ConstVal)]) -> String {
    let mut o: Vec<_> = overrides
        .iter()
        .map(|(n, v)| format!("{n}={}", v.key()))
        .collect();
    o.sort();
    format!("{module}#({})", o.join(","))
}

/// The result of elaborating one specialization.
pub struct Elaborated {
    pub spec: Spec,
    /// `spec.insts[i].spec` indexes this list until the driver resolves it.
    pub children: Vec<ChildRequest>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Elaborate `module` with `overrides`.
pub fn elaborate(
    module: &Module,
    overrides: &[(String, ConstVal)],
    lookup: &dyn ModuleLookup,
    sync_reset: Option<&SyncReset>,
) -> Elaborated {
    let mut e = Elab::new(module, lookup, sync_reset);
    e.spec.key = spec_key(&module.name, overrides);
    e.run(overrides);
    Elaborated {
        spec: e.spec,
        children: e.children,
        diagnostics: e.diags,
    }
}

/// A port of a module header: name, direction, width and signedness.
pub type HeaderPort = (String, Dir, u32, bool);

/// Port names, directions and widths of a module under `overrides`, without
/// elaborating its body. Used to size instance connections.
pub fn header_ports(
    module: &Module,
    overrides: &[(String, ConstVal)],
    lookup: &dyn ModuleLookup,
) -> Result<Vec<HeaderPort>, Vec<Diagnostic>> {
    let mut e = Elab::new(module, lookup, None);
    e.header(overrides);
    if e.diags.iter().any(|d| d.is_error()) {
        return Err(e.diags);
    }
    Ok(e.spec
        .ports
        .iter()
        .map(|p| {
            let v = e.spec.var(p.var);
            (p.name.clone(), p.dir, v.width, v.signed)
        })
        .collect())
}

// -------------------------------------------------------------------------
// Scopes
// -------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScopeId(usize);

/// A resolved type: width, signedness and bit numbering.
#[derive(Debug, Clone)]
struct TypeInfo {
    width: u32,
    signed: bool,
    msb: i64,
    lsb: i64,
}

impl TypeInfo {
    fn simple(width: u32, signed: bool) -> Self {
        TypeInfo {
            width,
            signed,
            msb: width as i64 - 1,
            lsb: 0,
        }
    }
    fn descending(&self) -> bool {
        self.msb >= self.lsb
    }
}

#[derive(Debug, Clone)]
enum ArrayKind {
    /// Not classified yet.
    Unknown,
    /// Written only at constant indices: one variable per element.
    Regs(Vec<VarId>),
    /// Written at a dynamic index: one `seq.hlmem`.
    Mem(MemId),
}

#[derive(Debug, Clone)]
struct ArrayInfo {
    name: String,
    elem: TypeInfo,
    /// Declared index bounds `[left:right]`.
    left: i64,
    right: i64,
    kind: ArrayKind,
    span: Span,
}

impl ArrayInfo {
    fn depth(&self) -> u64 {
        (self.left - self.right).unsigned_abs() + 1
    }
    /// Position of index `i`, if in range.
    fn position(&self, i: i64) -> Option<u64> {
        let (lo, hi) = (self.left.min(self.right), self.left.max(self.right));
        if i < lo || i > hi {
            return None;
        }
        Some((i - self.left).unsigned_abs())
    }
    fn lowest(&self) -> i64 {
        self.left.min(self.right)
    }
}

#[derive(Debug, Clone)]
enum Sym {
    Param(ConstVal),
    Var(VarId, TypeInfo),
    Array(usize),
    Type(TypeInfo),
}

#[derive(Debug)]
struct Scope {
    parent: Option<ScopeId>,
    names: HashMap<String, Sym>,
    /// Prefix for names declared here, such as `g_reg[3].`.
    prefix: String,
    genblk: u32,
}

/// Work collected from the module body after generate expansion.
enum Work<'a> {
    Assign(&'a ContAssign, ScopeId),
    NetInit(&'a VarDecl, ScopeId),
    Always(&'a Always, ScopeId),
    Inst(&'a Instance, ScopeId),
}

// -------------------------------------------------------------------------
// Process state
// -------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProcKind {
    Comb,
    Seq,
}

/// The value a process has assigned to a variable on the current path.
#[derive(Debug, Clone)]
struct Val {
    node: NodeId,
    /// Bits assigned on every path so far (combinational latch check).
    mask: Vec<bool>,
    /// A memory read assigned with `<=` (synchronous read port).
    read: Option<PortId>,
    /// `i1`: whether the read is the value on this path.
    sel: Option<NodeId>,
}

#[derive(Debug, Clone)]
struct Env {
    vals: BTreeMap<VarId, Val>,
    /// `i1` path condition, for memory write enables.
    cond: NodeId,
}

struct Proc {
    kind: ProcKind,
    id: usize,
    env: Env,
    clock: Option<VarId>,
    /// Variables assigned with `=` (temporaries in a sequential process).
    blocking: HashSet<VarId>,
    /// Variables assigned with `<=`.
    nonblocking: HashSet<VarId>,
    /// Variables assigned by the process at all (for FE305).
    targets: HashSet<VarId>,
    /// Memory writes, with the write statement span.
    mem_writes: Vec<(MemId, Span)>,
    /// The reset being tested, while lowering the clocked branch.
    reset: Option<VarId>,
}

/// How an expression's value is used, for the 4-state policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Assigned: `x` bits are don't-cares, `z` bits are tri-state (FE205).
    Value,
    /// Anywhere else: `x` and `z` are errors (FE202).
    Operand,
}

/// Lvalue resolved to a target.
enum LTarget {
    Var {
        var: VarId,
        ty: TypeInfo,
        select: Option<LSelect>,
    },
    MemElem {
        mem: MemId,
        array: usize,
        addr: NodeId,
    },
    Concat(Vec<LTarget>),
}

enum LSelect {
    /// Constant bits `[lo + w - 1 : lo]` (offsets in the vector).
    Const { lo: u32, width: u32 },
    /// A dynamic offset (saturated beyond the width), with validity.
    Dynamic {
        offset: NodeId,
        valid: NodeId,
        width: u32,
    },
}

struct Elab<'a> {
    module: &'a Module,
    lookup: &'a dyn ModuleLookup,
    sync_reset: Option<&'a SyncReset>,
    spec: Spec,
    children: Vec<ChildRequest>,
    diags: Vec<Diagnostic>,
    scopes: Vec<Scope>,
    arrays: Vec<ArrayInfo>,
    work: Vec<Work<'a>>,
    /// Var type info, by var id.
    types: Vec<TypeInfo>,
    /// Constructs that read each variable (for FE307).
    readers: HashMap<VarId, HashSet<usize>>,
    /// Module-level temporaries assigned with `=` in a sequential process.
    seq_temps: HashMap<VarId, usize>,
    proc: Option<Proc>,
    construct: usize,
    /// Suppress diagnostics and side effects (trial constant evaluation).
    trial: bool,
    trial_failed: bool,
}

type R<T> = Option<T>;

impl<'a> Elab<'a> {
    fn new(
        module: &'a Module,
        lookup: &'a dyn ModuleLookup,
        sync_reset: Option<&'a SyncReset>,
    ) -> Self {
        let spec = Spec {
            module: module.name.clone(),
            span: module.span,
            ..Default::default()
        };
        Elab {
            module,
            lookup,
            sync_reset,
            spec,
            children: Vec::new(),
            diags: Vec::new(),
            scopes: vec![Scope {
                parent: None,
                names: HashMap::new(),
                prefix: String::new(),
                genblk: 0,
            }],
            arrays: Vec::new(),
            work: Vec::new(),
            types: Vec::new(),
            readers: HashMap::new(),
            seq_temps: HashMap::new(),
            proc: None,
            construct: 0,
            trial: false,
            trial_failed: false,
        }
    }

    fn err(&mut self, code: u16, span: Span, msg: impl Into<String>) {
        if self.trial {
            self.trial_failed = true;
            return;
        }
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn g(&mut self) -> &mut Graph {
        &mut self.spec.graph
    }

    // ---------------------------------------------------------------------
    // Top level
    // ---------------------------------------------------------------------

    fn run(&mut self, overrides: &[(String, ConstVal)]) {
        self.header(overrides);
        let items = &self.module.items;
        self.collect(items, ScopeId(0));
        self.classify_arrays();
        let work = std::mem::take(&mut self.work);
        for (i, w) in work.iter().enumerate() {
            self.construct = i + 1;
            match w {
                Work::Assign(a, s) => self.cont_assign(&a.lhs, &a.rhs, a.span, *s),
                Work::NetInit(d, s) => {
                    if let Some(init) = &d.init {
                        let lhs = Expr {
                            kind: ExprKind::Ident(d.name.clone()),
                            span: d.span,
                        };
                        self.cont_assign(&lhs, init, d.span, *s);
                    }
                }
                Work::Always(a, s) => self.always(a, *s),
                Work::Inst(inst, s) => self.instance(inst, *s),
            }
        }
        self.check_temps();
    }

    /// Parameters and ports of the header.
    fn header(&mut self, overrides: &[(String, ConstVal)]) {
        let module = self.module;
        let overridable: Vec<&ParamDecl> = module.params.iter().filter(|p| !p.local).collect();
        for (name, _) in overrides {
            if !overridable.iter().any(|p| &p.name == name) {
                self.err(
                    601,
                    module.span,
                    format!(
                        "module '{}' has no parameter '{name}' to override",
                        module.name
                    ),
                );
            }
        }
        for p in &module.params {
            let ov = overrides
                .iter()
                .find(|(n, _)| n == &p.name)
                .map(|(_, v)| v.clone());
            self.param(p, ov, ScopeId(0));
        }
        for port in &module.ports {
            let Some(ty) = self.resolve_type(&port.ty, ScopeId(0)) else {
                continue;
            };
            let var = self.new_var(&port.name, ty.clone(), port.span, ScopeId(0));
            if port.dir == PortDir::Input {
                self.spec.var_mut(var).driver = Driver::Input;
            }
            self.spec.ports.push(Port {
                name: port.name.clone(),
                dir: match port.dir {
                    PortDir::Input => Dir::In,
                    PortDir::Output => Dir::Out,
                },
                var,
                span: port.span,
            });
        }
    }

    fn param(&mut self, p: &ParamDecl, ov: Option<ConstVal>, scope: ScopeId) {
        let value = match ov {
            Some(v) => v,
            None => {
                let Some(e) = &p.value else {
                    self.err(
                        601,
                        p.span,
                        format!("parameter '{}' does not evaluate to a constant", p.name),
                    );
                    return;
                };
                match self.const_eval(e, scope) {
                    Some(v) => v,
                    None => {
                        self.err(
                            601,
                            p.span,
                            format!("parameter '{}' does not evaluate to a constant", p.name),
                        );
                        return;
                    }
                }
            }
        };
        let value = match &p.ty {
            None => value,
            Some(t) => {
                let Some(ty) = self.resolve_type(t, scope) else {
                    return;
                };
                // Convert as an assignment to a variable of the type.
                let v = resize_const(&value, ty.width);
                ConstVal {
                    value: v,
                    signed: ty.signed,
                }
            }
        };
        self.declare(scope, &p.name, Sym::Param(value), p.span);
    }

    fn declare(&mut self, scope: ScopeId, name: &str, sym: Sym, span: Span) {
        let s = &mut self.scopes[scope.0];
        if s.names.contains_key(name) {
            self.err(100, span, format!("'{name}' is declared more than once"));
            return;
        }
        s.names.insert(name.to_string(), sym);
    }

    fn lookup_sym(&self, scope: ScopeId, name: &str) -> Option<Sym> {
        let mut s = Some(scope);
        while let Some(id) = s {
            if let Some(sym) = self.scopes[id.0].names.get(name) {
                return Some(sym.clone());
            }
            s = self.scopes[id.0].parent;
        }
        None
    }

    fn new_scope(&mut self, parent: ScopeId, prefix: String) -> ScopeId {
        self.scopes.push(Scope {
            parent: Some(parent),
            names: HashMap::new(),
            prefix,
            genblk: 0,
        });
        ScopeId(self.scopes.len() - 1)
    }

    fn new_var(&mut self, name: &str, ty: TypeInfo, span: Span, scope: ScopeId) -> VarId {
        let full = format!("{}{}", self.scopes[scope.0].prefix, name);
        let id = self.add_var(full, ty.clone(), span);
        self.declare(scope, name, Sym::Var(id, ty), span);
        id
    }

    fn add_var(&mut self, name: String, ty: TypeInfo, span: Span) -> VarId {
        let id = VarId(self.spec.vars.len() as u32);
        self.spec.vars.push(Var {
            name,
            width: ty.width,
            signed: ty.signed,
            driver: Driver::None,
            driver_span: Span::UNKNOWN,
            span,
            kind: SigKind::Data,
            data_read: None,
            clock_use: None,
            reset_use: None,
            local: false,
        });
        self.types.push(ty);
        id
    }

    // ---------------------------------------------------------------------
    // Types
    // ---------------------------------------------------------------------

    fn resolve_type(&mut self, t: &DataType, scope: ScopeId) -> Option<TypeInfo> {
        let default_signed = match &t.kind {
            TypeKind::Logic | TypeKind::Bit => false,
            TypeKind::Int | TypeKind::Integer => {
                if !t.packed.is_empty() {
                    self.err(
                        100,
                        t.span,
                        "unsupported SystemVerilog construct: packed dimension on 'int'",
                    );
                    return None;
                }
                return Some(TypeInfo::simple(32, t.signing.unwrap_or(true)));
            }
            TypeKind::Named(n) => match self.lookup_sym(scope, n) {
                Some(Sym::Type(ti)) => {
                    let mut ti = ti.clone();
                    if let Some(s) = t.signing {
                        ti.signed = s;
                    }
                    return Some(ti);
                }
                _ => {
                    self.err(107, t.span, format!("type '{n}' is not declared"));
                    return None;
                }
            },
            TypeKind::Enum(en) => {
                let base = match &en.base {
                    Some(b) => self.resolve_type(b, scope)?,
                    None => TypeInfo::simple(32, true),
                };
                // Labels are declared in the enclosing scope.
                let mut next = APInt::zero(nz(base.width));
                let mut labels = Vec::new();
                for (name, value, span) in &en.labels {
                    let v = match value {
                        Some(e) => {
                            let c = self.const_eval(e, scope)?;
                            resize_const(&c, base.width)
                        }
                        None => next.clone(),
                    };
                    next = v.add(&APInt::from_u64(1, nz(base.width)));
                    let cv = ConstVal {
                        value: v,
                        signed: base.signed,
                    };
                    labels.push((name.clone(), cv.clone()));
                    self.declare(scope, name, Sym::Param(cv), *span);
                }
                let _ = labels;
                return Some(base);
            }
        };
        let signed = t.signing.unwrap_or(default_signed);
        match t.packed.first() {
            None => Some(TypeInfo::simple(1, signed)),
            Some(r) => {
                let msb = self.const_int(&r.msb, scope)?;
                let lsb = self.const_int(&r.lsb, scope)?;
                let w = (msb - lsb).unsigned_abs() + 1;
                if w > u32::MAX as u64 / 2 {
                    self.err(100, t.span, "vector is too wide");
                    return None;
                }
                Some(TypeInfo {
                    width: w as u32,
                    signed,
                    msb,
                    lsb,
                })
            }
        }
    }

    /// A constant integer (for ranges, counts and indices).
    fn const_int(&mut self, e: &Expr, scope: ScopeId) -> Option<i64> {
        let v = self.const_eval(e, scope)?;
        let r = if v.signed {
            to_i64_checked(&v.value)
        } else {
            to_u64_checked(&v.value).and_then(|u| i64::try_from(u).ok())
        };
        if r.is_none() {
            self.err(601, e.span, "constant is too large");
        }
        r
    }

    /// Evaluate a constant expression. Reports FE601 when it is not constant.
    fn const_eval(&mut self, e: &Expr, scope: ScopeId) -> Option<ConstVal> {
        let (n, signed) = self.lower_self(e, scope, Use::Operand)?;
        match self.spec.graph.as_const(n) {
            Some(v) => Some(ConstVal {
                value: v.clone(),
                signed,
            }),
            None => {
                self.err(601, e.span, "expression does not evaluate to a constant");
                None
            }
        }
    }

    /// Like [`Self::const_eval`] but silent, with no side effects: `None` when
    /// the value is not a constant.
    fn try_const(&mut self, e: &Expr, scope: ScopeId) -> Option<ConstVal> {
        let saved_trial = (self.trial, self.trial_failed);
        let nodes = self.spec.graph.nodes.len();
        let reads: Vec<Option<Span>> = self.spec.vars.iter().map(|v| v.data_read).collect();
        let proc = self.proc.take();
        self.trial = true;
        self.trial_failed = false;
        let r = self.lower_self(e, scope, Use::Operand);
        let out = match r {
            Some((n, signed)) if !self.trial_failed => {
                self.spec.graph.as_const(n).map(|v| ConstVal {
                    value: v.clone(),
                    signed,
                })
            }
            _ => None,
        };
        self.spec.graph.nodes.truncate(nodes);
        for (v, r) in self.spec.vars.iter_mut().zip(reads) {
            v.data_read = r;
        }
        self.proc = proc;
        (self.trial, self.trial_failed) = saved_trial;
        out
    }

    // ---------------------------------------------------------------------
    // Collection and generate expansion
    // ---------------------------------------------------------------------

    fn collect(&mut self, items: &'a [Item], scope: ScopeId) {
        for item in items {
            match item {
                Item::Param(p) => self.param(p, None, scope),
                Item::Typedef(t) => {
                    if let Some(ti) = self.resolve_type(&t.ty, scope) {
                        self.declare(scope, &t.name, Sym::Type(ti), t.span);
                    }
                }
                Item::Var(d) => self.var_decl(d, scope),
                Item::Assign(a) => self.work.push(Work::Assign(a, scope)),
                Item::Always(a) => self.work.push(Work::Always(a, scope)),
                Item::Instance(i) => self.work.push(Work::Inst(i, scope)),
                Item::GenBlock(b) => {
                    let s = self.gen_scope(scope, b.label.as_deref(), None);
                    self.collect(&b.items, s);
                }
                Item::GenIf(g) => {
                    let mut chosen = None;
                    for (cond, block) in &g.arms {
                        let Some(c) = self.const_eval(cond, scope) else {
                            return;
                        };
                        if !c.value.is_zero() {
                            chosen = Some(block);
                            break;
                        }
                    }
                    if let Some(b) = chosen.or(g.otherwise.as_ref()) {
                        let s = self.gen_scope(scope, b.label.as_deref(), None);
                        self.collect(&b.items, s);
                    }
                }
                Item::GenCase(g) => {
                    let Some(v) = self.const_eval(&g.expr, scope) else {
                        return;
                    };
                    let mut chosen = None;
                    'arms: for (labels, block) in &g.arms {
                        for l in labels {
                            let Some(lv) = self.const_eval(l, scope) else {
                                return;
                            };
                            let w = v.width().max(lv.width());
                            if resize_const(&v, w) == resize_const(&lv, w) {
                                chosen = Some(block);
                                break 'arms;
                            }
                        }
                    }
                    if let Some(b) = chosen.or(g.default.as_ref()) {
                        let s = self.gen_scope(scope, b.label.as_deref(), None);
                        self.collect(&b.items, s);
                    }
                }
                Item::GenFor(g) => self.gen_for(g, scope),
            }
        }
    }

    fn gen_scope(&mut self, parent: ScopeId, label: Option<&str>, index: Option<i64>) -> ScopeId {
        let base = match label {
            Some(l) => l.to_string(),
            None => {
                self.scopes[parent.0].genblk += 1;
                format!("genblk{}", self.scopes[parent.0].genblk)
            }
        };
        let name = match index {
            Some(i) => format!("{base}[{i}]"),
            None => base,
        };
        let prefix = format!("{}{name}.", self.scopes[parent.0].prefix);
        self.new_scope(parent, prefix)
    }

    fn gen_for(&mut self, g: &'a GenFor, scope: ScopeId) {
        let Some(mut i) = self.const_eval(&g.init, scope) else {
            return;
        };
        // Genvars are integers.
        i = ConstVal {
            value: resize_const(&i, 32),
            signed: true,
        };
        let label = g.body.label.clone().unwrap_or_else(|| {
            self.scopes[scope.0].genblk += 1;
            format!("genblk{}", self.scopes[scope.0].genblk)
        });
        let mut count = 0u64;
        loop {
            // The condition and step see the genvar in a scope of their own.
            let cs = self.new_scope(scope, self.scopes[scope.0].prefix.clone());
            self.scopes[cs.0]
                .names
                .insert(g.genvar.clone(), Sym::Param(i.clone()));
            let Some(c) = self.const_eval(&g.cond, cs) else {
                return;
            };
            if c.value.is_zero() {
                break;
            }
            count += 1;
            if count > GEN_LOOP_LIMIT {
                self.err(
                    602,
                    g.span,
                    format!("generate loop does not terminate within {GEN_LOOP_LIMIT} iterations"),
                );
                return;
            }
            let iv = to_i64_checked(&i.value).unwrap_or(0);
            let body = self.gen_scope(scope, Some(&label), Some(iv));
            self.scopes[body.0]
                .names
                .insert(g.genvar.clone(), Sym::Param(i.clone()));
            self.collect(&g.body.items, body);
            let next = match &g.step {
                GenStep::Inc => i.value.add(&APInt::from_u64(1, nz(32))),
                GenStep::Dec => i.value.sub(&APInt::from_u64(1, nz(32))),
                GenStep::Assign(op, e) => {
                    let Some(rhs) = self.const_eval(e, cs) else {
                        return;
                    };
                    let r = resize_const(&rhs, 32);
                    match op.as_str() {
                        "" => r,
                        "+" => i.value.add(&r),
                        "-" => i.value.sub(&r),
                        "*" => i.value.mul(&r),
                        _ => {
                            self.err(
                                100,
                                g.span,
                                format!("unsupported SystemVerilog construct: genvar step '{op}='"),
                            );
                            return;
                        }
                    }
                }
            };
            i = ConstVal {
                value: next,
                signed: true,
            };
        }
    }

    fn var_decl(&mut self, d: &'a VarDecl, scope: ScopeId) {
        let Some(ty) = self.resolve_type(&d.ty, scope) else {
            return;
        };
        match &d.unpacked {
            None => {
                self.new_var(&d.name, ty, d.span, scope);
                if d.init.is_some() {
                    if d.net {
                        self.work.push(Work::NetInit(d, scope));
                    } else {
                        self.err(
                            120,
                            d.span,
                            format!("initial value of variable '{}' is not supported", d.name),
                        );
                    }
                }
            }
            Some(u) => {
                if d.init.is_some() {
                    self.err(
                        120,
                        d.span,
                        format!("initial value of array '{}' is not supported", d.name),
                    );
                }
                let (left, right) = match u {
                    Unpacked::Size(e) => {
                        let Some(n) = self.const_int(e, scope) else {
                            return;
                        };
                        if n <= 0 {
                            self.err(703, d.span, format!("'{}' has width 0", d.name));
                            return;
                        }
                        (0, n - 1)
                    }
                    Unpacked::Range(r) => {
                        let (Some(l), Some(h)) =
                            (self.const_int(&r.msb, scope), self.const_int(&r.lsb, scope))
                        else {
                            return;
                        };
                        (l, h)
                    }
                };
                let full = format!("{}{}", self.scopes[scope.0].prefix, d.name);
                self.arrays.push(ArrayInfo {
                    name: full,
                    elem: ty,
                    left,
                    right,
                    kind: ArrayKind::Unknown,
                    span: d.span,
                });
                let idx = self.arrays.len() - 1;
                self.declare(scope, &d.name, Sym::Array(idx), d.span);
            }
        }
    }

    /// Decide, for each unpacked array, whether it is a memory (some write
    /// uses a dynamic index) or an array of registers.
    fn classify_arrays(&mut self) {
        let mut dynamic: HashSet<usize> = HashSet::new();
        let work = std::mem::take(&mut self.work);
        for w in &work {
            match w {
                Work::Assign(a, s) => self.scan_lvalue(&a.lhs, *s, &mut dynamic),
                Work::Always(a, s) => self.scan_stmt(&a.body, *s, &mut dynamic),
                _ => {}
            }
        }
        self.work = work;
        for idx in 0..self.arrays.len() {
            let info = self.arrays[idx].clone();
            if dynamic.contains(&idx) {
                let depth = info.depth();
                let addr_width = clog2(depth).max(1);
                let mem = MemId(self.spec.mems.len() as u32);
                self.spec.mems.push(Mem {
                    name: info.name.clone(),
                    depth,
                    width: info.elem.width,
                    addr_width,
                    writes: Vec::new(),
                    span: info.span,
                });
                self.arrays[idx].kind = ArrayKind::Mem(mem);
            } else {
                let mut elems = Vec::new();
                let (lo, hi) = (info.left.min(info.right), info.left.max(info.right));
                // Elements in position order (position 0 is the left bound).
                let indices: Vec<i64> = if info.left <= info.right {
                    (lo..=hi).collect()
                } else {
                    (lo..=hi).rev().collect()
                };
                for i in indices {
                    let v =
                        self.add_var(format!("{}[{i}]", info.name), info.elem.clone(), info.span);
                    elems.push(v);
                }
                self.arrays[idx].kind = ArrayKind::Regs(elems);
            }
        }
    }

    fn scan_lvalue(&mut self, lhs: &Expr, scope: ScopeId, dynamic: &mut HashSet<usize>) {
        match &lhs.kind {
            ExprKind::Concat(parts) => {
                for p in parts {
                    self.scan_lvalue(p, scope, dynamic);
                }
            }
            ExprKind::Index(base, idx) => {
                if let ExprKind::Ident(n) = &base.kind {
                    if let Some(Sym::Array(a)) = self.lookup_sym(scope, n)
                        && self.try_const(idx, scope).is_none()
                    {
                        dynamic.insert(a);
                    }
                } else {
                    self.scan_lvalue(base, scope, dynamic);
                }
            }
            ExprKind::Part(base, _, _) | ExprKind::IndexedPart { base, .. } => {
                self.scan_lvalue(base, scope, dynamic)
            }
            _ => {}
        }
    }

    fn scan_stmt(&mut self, s: &Stmt, scope: ScopeId, dynamic: &mut HashSet<usize>) {
        match s {
            Stmt::Block { stmts, .. } => {
                for st in stmts {
                    self.scan_stmt(st, scope, dynamic);
                }
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                self.scan_stmt(then, scope, dynamic);
                if let Some(o) = otherwise {
                    self.scan_stmt(o, scope, dynamic);
                }
            }
            Stmt::Case { items, default, .. } => {
                for it in items {
                    self.scan_stmt(&it.body, scope, dynamic);
                }
                if let Some(d) = default {
                    self.scan_stmt(d, scope, dynamic);
                }
            }
            Stmt::Blocking { lhs, .. } | Stmt::Nonblocking { lhs, .. } => {
                self.scan_lvalue(lhs, scope, dynamic)
            }
            Stmt::Null => {}
        }
    }

    // ---------------------------------------------------------------------
    // Expression typing (self-determined size and sign)
    // ---------------------------------------------------------------------

    fn ty(&mut self, e: &Expr, scope: ScopeId) -> R<(u32, bool)> {
        Some(match &e.kind {
            ExprKind::Literal(l) => (l.width, l.signed),
            ExprKind::Fill(_) => (1, false),
            ExprKind::Ident(n) => match self.lookup_sym(scope, n) {
                Some(Sym::Param(c)) => (c.width(), c.signed),
                Some(Sym::Var(_, t)) => (t.width, t.signed),
                Some(Sym::Array(_)) => {
                    self.err(
                        100,
                        e.span,
                        format!("unsupported SystemVerilog construct: array '{n}' used as a value"),
                    );
                    return None;
                }
                Some(Sym::Type(t)) => (t.width, t.signed),
                None => {
                    self.err(107, e.span, format!("'{n}' is not declared"));
                    return None;
                }
            },
            ExprKind::Unary(op, a) => {
                let (w, s) = self.ty(a, scope)?;
                match op {
                    UnaryOp::Plus | UnaryOp::Neg | UnaryOp::Not => (w, s),
                    _ => (1, false),
                }
            }
            ExprKind::Binary(op, a, b) => {
                use BinaryOp::*;
                let (wa, sa) = self.ty(a, scope)?;
                let (wb, sb) = self.ty(b, scope)?;
                match op {
                    Add | Sub | Mul | Div | Mod | And | Or | Xor | Xnor => (wa.max(wb), sa && sb),
                    Pow => (wa, sa && sb),
                    Shl | Shr | AShl | AShr => (wa, sa),
                    Eq | Ne | Lt | Le | Gt | Ge | LogAnd | LogOr => (1, false),
                }
            }
            ExprKind::Cond(_, t, f) => {
                let (wt, st) = self.ty(t, scope)?;
                let (wf, sf) = self.ty(f, scope)?;
                (wt.max(wf), st && sf)
            }
            ExprKind::Concat(parts) => {
                let mut w = 0u32;
                for p in parts {
                    w = w.checked_add(self.ty(p, scope)?.0)?;
                }
                (w, false)
            }
            ExprKind::Replicate(n, parts) => {
                let count = self.const_int(n, scope)?;
                if count <= 0 {
                    self.err(100, n.span, "replication count must be a positive constant");
                    return None;
                }
                let mut w = 0u32;
                for p in parts {
                    w = w.checked_add(self.ty(p, scope)?.0)?;
                }
                (w.checked_mul(count as u32)?, false)
            }
            ExprKind::Index(base, _) => match self.array_of(base, scope) {
                Some(a) => {
                    let el = &self.arrays[a].elem;
                    (el.width, el.signed)
                }
                None => {
                    self.ty(base, scope)?;
                    (1, false)
                }
            },
            ExprKind::Part(_, h, l) => {
                let h = self.const_int(h, scope)?;
                let l = self.const_int(l, scope)?;
                ((h - l).unsigned_abs() as u32 + 1, false)
            }
            ExprKind::IndexedPart { width, .. } => {
                let w = self.const_int(width, scope)?;
                if w <= 0 {
                    self.err(
                        100,
                        width.span,
                        "indexed part-select width must be a positive constant",
                    );
                    return None;
                }
                (w as u32, false)
            }
            ExprKind::SysCall(name, args) => match name.as_str() {
                "$signed" => (self.ty(&args[0], scope)?.0, true),
                "$unsigned" => (self.ty(&args[0], scope)?.0, false),
                _ => (32, true),
            },
            ExprKind::BitsOfType(_) => (32, true),
            ExprKind::SizeCast(n, inner) => {
                let w = self.const_int(n, scope)?;
                if w <= 0 {
                    self.err(703, n.span, "cast width must be positive");
                    return None;
                }
                let (_, s) = self.ty(inner, scope)?;
                (w as u32, s)
            }
            ExprKind::SignCast(s, inner) => (self.ty(inner, scope)?.0, *s),
        })
    }

    /// `Some(array)` when `base` names an unpacked array.
    fn array_of(&self, base: &Expr, scope: ScopeId) -> Option<usize> {
        if let ExprKind::Ident(n) = &base.kind
            && let Some(Sym::Array(a)) = self.lookup_sym(scope, n)
        {
            return Some(a);
        }
        None
    }

    // ---------------------------------------------------------------------
    // Expression lowering
    // ---------------------------------------------------------------------

    /// Lower at the self-determined size.
    fn lower_self(&mut self, e: &Expr, scope: ScopeId, u: Use) -> R<(NodeId, bool)> {
        let (w, s) = self.ty(e, scope)?;
        let n = self.lower(e, scope, w, s, u)?;
        Some((n, s))
    }

    /// Lower as the right-hand side of an assignment to `w` bits.
    fn lower_assign(&mut self, e: &Expr, scope: ScopeId, w: u32) -> R<NodeId> {
        let (ew, s) = self.ty(e, scope)?;
        let cw = ew.max(w);
        let n = self.lower(e, scope, cw, s, Use::Value)?;
        Some(self.g().resize(n, w, s, e.span))
    }

    /// Lower `e` in a context of width `w` and signedness `s` (§11.8.2).
    fn lower(&mut self, e: &Expr, scope: ScopeId, w: u32, s: bool, u: Use) -> R<NodeId> {
        let sp = e.span;
        match &e.kind {
            ExprKind::Literal(l) => {
                if l.has_xz() {
                    if u == Use::Operand {
                        self.err(
                            202,
                            sp,
                            format!("x/z bits in constant '{}' used as an operand", l.text),
                        );
                        return None;
                    }
                    if l.has_z() {
                        self.err(205, sp, "driving 'z' (tri-state) is not supported");
                        return None;
                    }
                }
                let v = from_bits(&l.value);
                let n = self.g().konst_x(v, l.has_xz(), sp);
                Some(self.g().resize(n, w, s, sp))
            }
            ExprKind::Fill(b) => match b {
                FillBit::Zero => Some(self.g().zero(w, sp)),
                FillBit::One => Some(self.g().ones(w, sp)),
                FillBit::X => {
                    if u == Use::Operand {
                        self.err(202, sp, "'x used as an operand");
                        return None;
                    }
                    Some(self.g().konst_x(APInt::zero(nz(w)), true, sp))
                }
                FillBit::Z => {
                    if u == Use::Operand {
                        self.err(202, sp, "'z used as an operand");
                    } else {
                        self.err(205, sp, "driving 'z' (tri-state) is not supported");
                    }
                    None
                }
            },
            ExprKind::Ident(n) => {
                let node = self.read_ident(n, scope, sp)?;
                let ns = match self.lookup_sym(scope, n) {
                    Some(Sym::Param(c)) => c.signed,
                    Some(Sym::Var(_, t)) => t.signed,
                    _ => false,
                };
                let _ = ns;
                Some(self.g().resize(node, w, s, sp))
            }
            ExprKind::Unary(op, a) => match op {
                UnaryOp::Plus => self.lower(a, scope, w, s, Use::Operand),
                UnaryOp::Neg => {
                    let x = self.lower(a, scope, w, s, Use::Operand)?;
                    Some(self.g().neg(x, sp))
                }
                UnaryOp::Not => {
                    let x = self.lower(a, scope, w, s, Use::Operand)?;
                    Some(self.g().not(x, sp))
                }
                _ => {
                    let (x, _) = self.lower_self(a, scope, Use::Operand)?;
                    let g = self.g();
                    let r = match op {
                        UnaryOp::LogNot => {
                            let b = g.to_bool(x, sp);
                            g.not(b, sp)
                        }
                        UnaryOp::RedAnd => g.reduce(0, x, sp),
                        UnaryOp::RedOr => g.reduce(1, x, sp),
                        UnaryOp::RedXor => g.reduce(2, x, sp),
                        UnaryOp::RedNand => {
                            let r = g.reduce(0, x, sp);
                            g.not(r, sp)
                        }
                        UnaryOp::RedNor => {
                            let r = g.reduce(1, x, sp);
                            g.not(r, sp)
                        }
                        _ => {
                            let r = g.reduce(2, x, sp);
                            g.not(r, sp)
                        }
                    };
                    Some(g.resize(r, w, false, sp))
                }
            },
            ExprKind::Binary(op, a, b) => self.lower_binary(*op, a, b, scope, w, s, sp),
            ExprKind::Cond(c, t, f) => {
                let (cn, _) = self.lower_self(c, scope, Use::Operand)?;
                let cb = self.g().to_bool(cn, sp);
                let tn = self.lower(t, scope, w, s, u)?;
                let fn_ = self.lower(f, scope, w, s, u)?;
                Some(self.g().mux(cb, tn, fn_, sp))
            }
            ExprKind::Concat(parts) => {
                let mut ns = Vec::new();
                for p in parts {
                    ns.push(self.lower_self(p, scope, u)?.0);
                }
                let c = self.g().concat(ns, sp);
                Some(self.g().resize(c, w, false, sp))
            }
            ExprKind::Replicate(n, parts) => {
                let count = self.const_int(n, scope)?;
                let mut ns = Vec::new();
                for p in parts {
                    ns.push(self.lower_self(p, scope, u)?.0);
                }
                let c = self.g().concat(ns, sp);
                let r = self.g().replicate(c, count as u32, sp);
                Some(self.g().resize(r, w, false, sp))
            }
            ExprKind::Index(base, idx) => {
                let (n, signed) = self.lower_index(base, idx, scope, sp)?;
                Some(self.g().resize(n, w, s && signed, sp))
            }
            ExprKind::Part(base, h, l) => {
                let (bn, bt) = self.select_base(base, scope)?;
                let h = self.const_int(h, scope)?;
                let l = self.const_int(l, scope)?;
                let (lo, width) = self.const_part(&bt, h, l, base, sp)?;
                let x = self.g().extract(bn, lo, width, sp);
                Some(self.g().resize(x, w, false, sp))
            }
            ExprKind::IndexedPart {
                base,
                start,
                width,
                up,
            } => {
                let (bn, bt) = self.select_base(base, scope)?;
                let pw = self.const_int(width, scope)? as u32;
                let sel = self.indexed_select(&bt, start, pw, *up, scope, base, sp)?;
                let x = match sel {
                    LSelect::Const { lo, width } => self.g().extract(bn, lo, width, sp),
                    LSelect::Dynamic {
                        offset,
                        valid,
                        width,
                    } => {
                        let bw = bt.width;
                        let g = self.g();
                        let amt = g.resize(offset, bw, false, sp);
                        let sh = g.binary(Op::ShrU, bn, amt, sp);
                        let x = if width <= bw {
                            g.extract(sh, 0, width, sp)
                        } else {
                            g.resize(sh, width, false, sp)
                        };
                        let z = g.konst_x(APInt::zero(nz(width)), true, sp);
                        g.mux(valid, x, z, sp)
                    }
                };
                Some(self.g().resize(x, w, false, sp))
            }
            ExprKind::SysCall(name, args) => match name.as_str() {
                "$signed" | "$unsigned" => {
                    let (x, _) = self.lower_self(&args[0], scope, u)?;
                    Some(self.g().resize(x, w, s, sp))
                }
                "$clog2" => {
                    let v = self.const_eval(&args[0], scope)?;
                    let n = to_u64_checked(&v.value).unwrap_or(u64::MAX);
                    let c = self.g().u64(clog2(n) as u64, 32, sp);
                    Some(self.g().resize(c, w, s, sp))
                }
                _ => {
                    // $bits(expr) or $bits(type name)
                    let bits = match &args[0].kind {
                        ExprKind::Ident(n) => match self.lookup_sym(scope, n) {
                            Some(Sym::Array(a)) => {
                                let ai = &self.arrays[a];
                                ai.elem.width as u64 * ai.depth()
                            }
                            _ => self.ty(&args[0], scope)?.0 as u64,
                        },
                        _ => self.ty(&args[0], scope)?.0 as u64,
                    };
                    let c = self.g().u64(bits, 32, sp);
                    Some(self.g().resize(c, w, s, sp))
                }
            },
            ExprKind::BitsOfType(t) => {
                let ti = self.resolve_type(t, scope)?;
                let c = self.g().u64(ti.width as u64, 32, sp);
                Some(self.g().resize(c, w, s, sp))
            }
            ExprKind::SizeCast(n, inner) => {
                let cw = self.const_int(n, scope)? as u32;
                let (iw, is) = self.ty(inner, scope)?;
                let x = self.lower(inner, scope, iw.max(cw), is, u)?;
                let x = self.g().resize(x, cw, is, sp);
                Some(self.g().resize(x, w, s, sp))
            }
            ExprKind::SignCast(_, inner) => {
                let (x, _) = self.lower_self(inner, scope, u)?;
                Some(self.g().resize(x, w, s, sp))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lower_binary(
        &mut self,
        op: BinaryOp,
        a: &Expr,
        b: &Expr,
        scope: ScopeId,
        w: u32,
        s: bool,
        sp: Span,
    ) -> R<NodeId> {
        use BinaryOp::*;
        match op {
            Add | Sub | Mul | Div | Mod | And | Or | Xor | Xnor => {
                let x = self.lower(a, scope, w, s, Use::Operand)?;
                let y = self.lower(b, scope, w, s, Use::Operand)?;
                let g = self.g();
                Some(match op {
                    Add => g.binary(Op::Add, x, y, sp),
                    Sub => g.binary(Op::Sub, x, y, sp),
                    Mul => g.binary(Op::Mul, x, y, sp),
                    Div => g.binary(if s { Op::DivS } else { Op::DivU }, x, y, sp),
                    Mod => g.binary(if s { Op::ModS } else { Op::ModU }, x, y, sp),
                    And => g.bitwise(0, vec![x, y], sp),
                    Or => g.bitwise(1, vec![x, y], sp),
                    Xor => g.bitwise(2, vec![x, y], sp),
                    _ => {
                        let r = g.bitwise(2, vec![x, y], sp);
                        g.not(r, sp)
                    }
                })
            }
            Pow => {
                let x = self.lower(a, scope, w, s, Use::Operand)?;
                let (y, ys) = self.lower_self(b, scope, Use::Operand)?;
                let (Some(xv), Some(yv)) = (
                    self.spec.graph.as_const(x).cloned(),
                    self.spec.graph.as_const(y).cloned(),
                ) else {
                    self.err(110, sp, "'**' needs constant operands");
                    return None;
                };
                let neg = ys && bits_of(&yv).last().copied().unwrap_or(false);
                let e = if neg {
                    0
                } else {
                    to_u64_checked(&yv).unwrap_or(u64::MAX)
                };
                if e > 4096 && !(xv.is_zero() || to_u64_checked(&xv) == Some(1)) {
                    self.err(110, sp, "'**' exponent is too large");
                    return None;
                }
                let mut acc = APInt::from_u64(1, nz(w));
                for _ in 0..e.min(4096) {
                    acc = acc.mul(&xv);
                }
                if neg {
                    // Negative exponents: x ** -n is 0 unless |x| == 1.
                    acc = APInt::zero(nz(w));
                }
                Some(self.g().konst(acc, sp))
            }
            Shl | Shr | AShl | AShr => {
                let x = self.lower(a, scope, w, s, Use::Operand)?;
                let (amt, _) = self.lower_self(b, scope, Use::Operand)?;
                let g = self.g();
                let amt = g.shift_amount(amt, w, sp);
                Some(match op {
                    Shl | AShl => g.binary(Op::Shl, x, amt, sp),
                    Shr => g.binary(Op::ShrU, x, amt, sp),
                    _ => g.binary(if s { Op::ShrS } else { Op::ShrU }, x, amt, sp),
                })
            }
            Eq | Ne | Lt | Le | Gt | Ge => {
                let (wa, sa) = self.ty(a, scope)?;
                let (wb, sb) = self.ty(b, scope)?;
                let cw = wa.max(wb);
                let cs = sa && sb;
                let x = self.lower(a, scope, cw, cs, Use::Operand)?;
                let y = self.lower(b, scope, cw, cs, Use::Operand)?;
                let p = match (op, cs) {
                    (Eq, _) => Pred::Eq,
                    (Ne, _) => Pred::Ne,
                    (Lt, true) => Pred::Slt,
                    (Lt, false) => Pred::Ult,
                    (Le, true) => Pred::Sle,
                    (Le, false) => Pred::Ule,
                    (Gt, true) => Pred::Sgt,
                    (Gt, false) => Pred::Ugt,
                    (Ge, true) => Pred::Sge,
                    _ => Pred::Uge,
                };
                let g = self.g();
                let r = g.icmp(p, x, y, sp);
                Some(g.resize(r, w, false, sp))
            }
            LogAnd | LogOr => {
                let (x, _) = self.lower_self(a, scope, Use::Operand)?;
                let (y, _) = self.lower_self(b, scope, Use::Operand)?;
                let g = self.g();
                let xb = g.to_bool(x, sp);
                let yb = g.to_bool(y, sp);
                let r = if op == LogAnd {
                    g.bitwise(0, vec![xb, yb], sp)
                } else {
                    g.bitwise(1, vec![xb, yb], sp)
                };
                Some(g.resize(r, w, false, sp))
            }
        }
    }

    /// Read a name as data.
    fn read_ident(&mut self, n: &str, scope: ScopeId, sp: Span) -> R<NodeId> {
        match self.lookup_sym(scope, n) {
            Some(Sym::Param(c)) => Some(self.g().konst(c.value, sp)),
            Some(Sym::Var(v, _)) => self.read_var(v, sp),
            Some(Sym::Array(_)) => {
                self.err(
                    100,
                    sp,
                    format!("unsupported SystemVerilog construct: array '{n}' used as a value"),
                );
                None
            }
            Some(Sym::Type(_)) => {
                self.err(100, sp, format!("type '{n}' used as a value"));
                None
            }
            None => {
                self.err(107, sp, format!("'{n}' is not declared"));
                None
            }
        }
    }

    fn read_var(&mut self, v: VarId, sp: Span) -> R<NodeId> {
        if self.trial {
            // Not a constant.
            self.trial_failed = true;
            return Some(self.spec.graph.var(v, self.types[v.0 as usize].width, sp));
        }
        let w = self.types[v.0 as usize].width;
        if let Some(p) = &self.proc {
            if let Some(r) = p.reset
                && r == v
            {
                self.err(
                    408,
                    sp,
                    format!("reset '{}' is used as data", self.spec.var(v).name),
                );
                return None;
            }
            // The outermost test of a declared synchronous reset is not a
            // read. Any other use would make the reset ordinary logic.
            let var = self.spec.var(v);
            if p.kind == ProcKind::Seq
                && !var.local
                && self.sync_reset.is_some_and(|r| r.port == var.name)
            {
                let msg = format!(
                    "declared reset '{}' must be tested by the outermost 'if' of the process",
                    var.name
                );
                self.err(410, sp, msg);
                return None;
            }
            let in_env = p.env.vals.get(&v).cloned();
            let comb = p.kind == ProcKind::Comb;
            let targeted = p.targets.contains(&v);
            let blocking = p.blocking.contains(&v);
            let local = self.spec.var(v).local;
            if comb && targeted {
                match in_env {
                    Some(val) if val.mask.iter().all(|b| *b) => return Some(val.node),
                    _ => {
                        self.err(
                            305,
                            sp,
                            format!(
                                "'{}' is read before it is assigned in a combinational process (latch)",
                                self.spec.var(v).name
                            ),
                        );
                        return None;
                    }
                }
            }
            if !comb && (blocking || local) {
                match in_env {
                    Some(val) if val.mask.iter().all(|b| *b) => return Some(val.node),
                    _ if local || blocking => {
                        self.err(
                            307,
                            sp,
                            format!(
                                "'{}' is read before it is assigned in a sequential process",
                                self.spec.var(v).name
                            ),
                        );
                        return None;
                    }
                    _ => {}
                }
            }
        }
        let var = self.spec.var_mut(v);
        if var.data_read.is_none() {
            var.data_read = Some(sp);
        }
        self.readers.entry(v).or_default().insert(self.construct);
        Some(self.spec.graph.var(v, w, sp))
    }

    /// The value and type of the vector a select applies to.
    fn select_base(&mut self, base: &Expr, scope: ScopeId) -> R<(NodeId, TypeInfo)> {
        match &base.kind {
            ExprKind::Ident(n) => match self.lookup_sym(scope, n) {
                Some(Sym::Var(v, t)) => Some((self.read_var(v, base.span)?, t)),
                Some(Sym::Param(c)) => {
                    let t = TypeInfo::simple(c.width(), c.signed);
                    Some((self.g().konst(c.value, base.span), t))
                }
                _ => {
                    let (n, s) = self.lower_self(base, scope, Use::Operand)?;
                    let w = self.spec.graph.width(n);
                    Some((n, TypeInfo::simple(w, s)))
                }
            },
            ExprKind::Index(ab, idx) if self.array_of(ab, scope).is_some() => {
                let a = self.array_of(ab, scope).expect("array");
                let (n, _) = self.lower_index(ab, idx, scope, base.span)?;
                Some((n, self.arrays[a].elem.clone()))
            }
            _ => {
                self.err(
                    100,
                    base.span,
                    "unsupported SystemVerilog construct: select of an expression",
                );
                None
            }
        }
    }

    /// Offsets of the constant part-select `[h:l]` of a vector of type `t`.
    fn const_part(&mut self, t: &TypeInfo, h: i64, l: i64, base: &Expr, sp: Span) -> R<(u32, u32)> {
        let off = |i: i64| if t.descending() { i - t.lsb } else { t.lsb - i };
        let (oh, ol) = (off(h), off(l));
        let name = expr_name(base);
        if oh < 0 || ol < 0 || oh >= t.width as i64 || ol >= t.width as i64 {
            self.err(
                701,
                sp,
                format!(
                    "constant select [{h}:{l}] is outside '{name}[{}:{}]'",
                    t.msb, t.lsb
                ),
            );
            return None;
        }
        if oh < ol {
            self.err(
                701,
                sp,
                format!(
                    "part-select [{h}:{l}] is reversed for '{name}[{}:{}]'",
                    t.msb, t.lsb
                ),
            );
            return None;
        }
        Some((ol as u32, (oh - ol) as u32 + 1))
    }

    /// The offset of bit `idx` of a vector of type `t`, as a dynamic node.
    fn dynamic_offset(
        &mut self,
        t: &TypeInfo,
        idx: NodeId,
        idx_signed: bool,
        sp: Span,
    ) -> (NodeId, NodeId) {
        let iw = self.spec.graph.width(idx);
        let g = self.g();
        if t.descending() && t.lsb == 0 && !idx_signed {
            let one = g.u64(1, 1, sp);
            return (idx, one);
        }
        // Compute in a signed width wide enough for idx and lsb.
        let lw = 64 - t.lsb.unsigned_abs().leading_zeros() + 2;
        let k = iw.max(lw).max(t.width.ilog2() + 2) + 1;
        let ix = g.resize(idx, k, idx_signed, sp);
        let lsb = g.konst(APInt::from_i64(t.lsb, nz(k)), sp);
        let off = if t.descending() {
            g.sub(ix, lsb, sp)
        } else {
            g.sub(lsb, ix, sp)
        };
        let zero = g.zero(k, sp);
        let width = g.u64(t.width as u64, k, sp);
        let ge0 = g.icmp(Pred::Sge, off, zero, sp);
        let ltw = g.icmp(Pred::Slt, off, width, sp);
        let valid = g.and2(ge0, ltw, sp);
        (off, valid)
    }

    /// `v[i]` on a vector or an array.
    fn lower_index(
        &mut self,
        base: &Expr,
        idx: &Expr,
        scope: ScopeId,
        sp: Span,
    ) -> R<(NodeId, bool)> {
        if let Some(a) = self.array_of(base, scope) {
            return self.read_array(a, idx, scope, sp);
        }
        let (bn, bt) = self.select_base(base, scope)?;
        if let Some(c) = self.try_const(idx, scope) {
            let i = const_i64(&c);
            let off = if bt.descending() {
                i - bt.lsb
            } else {
                bt.lsb - i
            };
            if off < 0 || off >= bt.width as i64 {
                self.err(
                    701,
                    sp,
                    format!(
                        "constant select [{i}] is outside '{}[{}:{}]'",
                        expr_name(base),
                        bt.msb,
                        bt.lsb
                    ),
                );
                return None;
            }
            return Some((self.g().extract(bn, off as u32, 1, sp), false));
        }
        let (ix, is) = self.lower_self(idx, scope, Use::Operand)?;
        let (off, valid) = self.dynamic_offset(&bt, ix, is, sp);
        let g = self.g();
        let amt = g.shift_amount(off, bt.width, sp);
        let sh = g.binary(Op::ShrU, bn, amt, sp);
        let bit = g.extract(sh, 0, 1, sp);
        let z = g.konst_x(APInt::zero(nz(1)), true, sp);
        Some((g.mux(valid, bit, z, sp), false))
    }

    fn read_array(&mut self, a: usize, idx: &Expr, scope: ScopeId, sp: Span) -> R<(NodeId, bool)> {
        let info = self.arrays[a].clone();
        match &info.kind {
            ArrayKind::Mem(_) => {
                self.err(
                    503,
                    sp,
                    format!(
                        "memory '{}' may only be read by a nonblocking assignment of the whole word in a clocked process",
                        info.name
                    ),
                );
                None
            }
            ArrayKind::Unknown => None,
            ArrayKind::Regs(elems) => {
                if let Some(c) = self.try_const(idx, scope) {
                    let i = const_i64(&c);
                    let Some(pos) = info.position(i) else {
                        self.err(
                            701,
                            sp,
                            format!(
                                "constant index [{i}] is outside '{}[{}:{}]'",
                                info.name, info.left, info.right
                            ),
                        );
                        return None;
                    };
                    let v = elems[pos as usize];
                    return Some((self.read_var(v, sp)?, info.elem.signed));
                }
                let (ix, is) = self.lower_self(idx, scope, Use::Operand)?;
                // A chain of muxes: out of range is a don't-care (0).
                let iw = self.spec.graph.width(ix);
                let k = iw
                    .max(64 - info.lowest().unsigned_abs().leading_zeros() + 2)
                    .max(clog2(info.depth() + 1) + 2)
                    + 1;
                let ixk = self.g().resize(ix, k, is, sp);
                let mut acc = self.g().konst_x(APInt::zero(nz(info.elem.width)), true, sp);
                let indices: Vec<i64> = {
                    let (lo, hi) = (info.left.min(info.right), info.left.max(info.right));
                    (lo..=hi).collect()
                };
                for i in indices.into_iter().rev() {
                    let pos = info.position(i).expect("in range") as usize;
                    let ev = self.read_var(elems[pos], sp)?;
                    let g = self.g();
                    let c = g.konst(APInt::from_i64(i, nz(k)), sp);
                    let hit = g.icmp(Pred::Eq, ixk, c, sp);
                    acc = g.mux(hit, ev, acc, sp);
                }
                Some((acc, info.elem.signed))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn indexed_select(
        &mut self,
        t: &TypeInfo,
        start: &Expr,
        pw: u32,
        up: bool,
        scope: ScopeId,
        base: &Expr,
        sp: Span,
    ) -> R<LSelect> {
        if let Some(c) = self.try_const(start, scope) {
            let b = const_i64(&c);
            let (h, l) = if up == t.descending() {
                (b + pw as i64 - 1, b)
            } else {
                (b, b - pw as i64 + 1)
            };
            let (h, l) = if t.descending() { (h, l) } else { (l, h) };
            let (lo, width) = self.const_part(t, h, l, base, sp)?;
            return Some(LSelect::Const { lo, width });
        }
        if !t.descending() {
            self.err(100, sp, "unsupported SystemVerilog construct: dynamic indexed part-select of an ascending vector");
            return None;
        }
        let (ix, is) = self.lower_self(start, scope, Use::Operand)?;
        let (off, valid) = self.dynamic_offset(t, ix, is, sp);
        let off = if up {
            off
        } else {
            let ow = self.spec.graph.width(off);
            let g = self.g();
            let d = g.u64(pw as u64 - 1, ow, sp);
            g.sub(off, d, sp)
        };
        Some(LSelect::Dynamic {
            offset: off,
            valid,
            width: pw,
        })
    }

    // ---------------------------------------------------------------------
    // Lvalues
    // ---------------------------------------------------------------------

    fn lvalue(&mut self, e: &Expr, scope: ScopeId) -> R<LTarget> {
        match &e.kind {
            ExprKind::Ident(n) => match self.lookup_sym(scope, n) {
                Some(Sym::Var(var, ty)) => Some(LTarget::Var {
                    var,
                    ty,
                    select: None,
                }),
                Some(Sym::Array(_)) => {
                    self.err(100, e.span, format!("unsupported SystemVerilog construct: assignment to the whole array '{n}'"));
                    None
                }
                Some(_) => {
                    self.err(100, e.span, format!("'{n}' cannot be assigned"));
                    None
                }
                None => {
                    self.err(107, e.span, format!("'{n}' is not declared"));
                    None
                }
            },
            ExprKind::Concat(parts) => {
                let mut ts = Vec::new();
                for p in parts {
                    ts.push(self.lvalue(p, scope)?);
                }
                Some(LTarget::Concat(ts))
            }
            ExprKind::Index(base, idx) => {
                if let Some(a) = self.array_of(base, scope) {
                    let info = self.arrays[a].clone();
                    return match info.kind {
                        ArrayKind::Regs(ref elems) => {
                            let c = self.try_const(idx, scope)?;
                            let i = const_i64(&c);
                            let Some(pos) = info.position(i) else {
                                self.err(
                                    701,
                                    e.span,
                                    format!(
                                        "constant index [{i}] is outside '{}[{}:{}]'",
                                        info.name, info.left, info.right
                                    ),
                                );
                                return None;
                            };
                            Some(LTarget::Var {
                                var: elems[pos as usize],
                                ty: info.elem.clone(),
                                select: None,
                            })
                        }
                        ArrayKind::Mem(mem) => {
                            let (ix, is) = self.lower_self(idx, scope, Use::Operand)?;
                            let addr = self.mem_address(&info, ix, is, e.span);
                            Some(LTarget::MemElem {
                                mem,
                                array: a,
                                addr,
                            })
                        }
                        ArrayKind::Unknown => None,
                    };
                }
                let (var, ty) = self.lvalue_var(base, scope)?;
                if let Some(c) = self.try_const(idx, scope) {
                    let i = const_i64(&c);
                    let off = if ty.descending() {
                        i - ty.lsb
                    } else {
                        ty.lsb - i
                    };
                    if off < 0 || off >= ty.width as i64 {
                        self.err(
                            701,
                            e.span,
                            format!(
                                "constant select [{i}] is outside '{}[{}:{}]'",
                                expr_name(base),
                                ty.msb,
                                ty.lsb
                            ),
                        );
                        return None;
                    }
                    return Some(LTarget::Var {
                        var,
                        ty,
                        select: Some(LSelect::Const {
                            lo: off as u32,
                            width: 1,
                        }),
                    });
                }
                let (ix, is) = self.lower_self(idx, scope, Use::Operand)?;
                let (off, valid) = self.dynamic_offset(&ty, ix, is, e.span);
                Some(LTarget::Var {
                    var,
                    ty,
                    select: Some(LSelect::Dynamic {
                        offset: off,
                        valid,
                        width: 1,
                    }),
                })
            }
            ExprKind::Part(base, h, l) => {
                let (var, ty) = self.lvalue_var(base, scope)?;
                let h = self.const_int(h, scope)?;
                let l = self.const_int(l, scope)?;
                let (lo, width) = self.const_part(&ty, h, l, base, e.span)?;
                Some(LTarget::Var {
                    var,
                    ty,
                    select: Some(LSelect::Const { lo, width }),
                })
            }
            ExprKind::IndexedPart {
                base,
                start,
                width,
                up,
            } => {
                let (var, ty) = self.lvalue_var(base, scope)?;
                let pw = self.const_int(width, scope)? as u32;
                let sel = self.indexed_select(&ty, start, pw, *up, scope, base, e.span)?;
                Some(LTarget::Var {
                    var,
                    ty,
                    select: Some(sel),
                })
            }
            _ => {
                self.err(
                    100,
                    e.span,
                    "unsupported SystemVerilog construct: assignment target",
                );
                None
            }
        }
    }

    /// The variable under a select on the left-hand side.
    fn lvalue_var(&mut self, base: &Expr, scope: ScopeId) -> R<(VarId, TypeInfo)> {
        match self.lvalue(base, scope)? {
            LTarget::Var {
                var,
                ty,
                select: None,
            } => Some((var, ty)),
            _ => {
                self.err(
                    100,
                    base.span,
                    "unsupported SystemVerilog construct: nested select on the left-hand side",
                );
                None
            }
        }
    }

    fn ltarget_width(&self, t: &LTarget) -> u32 {
        match t {
            LTarget::Var { ty, select, .. } => match select {
                None => ty.width,
                Some(LSelect::Const { width, .. }) | Some(LSelect::Dynamic { width, .. }) => *width,
            },
            LTarget::MemElem { array, .. } => self.arrays[*array].elem.width,
            LTarget::Concat(ts) => ts.iter().map(|t| self.ltarget_width(t)).sum(),
        }
    }

    fn mem_address(&mut self, info: &ArrayInfo, ix: NodeId, is: bool, sp: Span) -> NodeId {
        // Address = index - lowest bound, at the address width.
        let aw = clog2(info.depth()).max(1);
        let lo = info.lowest();
        let iw = self.spec.graph.width(ix);
        let g = self.g();
        if lo == 0 && info.left <= info.right {
            return g.resize(ix, aw.max(1), is, sp);
        }
        let k = iw.max(aw) + 2;
        let ixk = g.resize(ix, k, is, sp);
        let c = g.konst(APInt::from_i64(info.left, nz(k)), sp);
        let off = if info.left <= info.right {
            g.sub(ixk, c, sp)
        } else {
            g.sub(c, ixk, sp)
        };
        g.resize(off, aw, false, sp)
    }

    /// Is `ix` (as written) inside the memory's address range?
    fn mem_in_range(
        &mut self,
        info: &ArrayInfo,
        idx: &Expr,
        scope: ScopeId,
        sp: Span,
    ) -> R<NodeId> {
        let (ix, is) = self.lower_self(idx, scope, Use::Operand)?;
        let iw = self.spec.graph.width(ix);
        let (lo, hi) = (info.left.min(info.right), info.left.max(info.right));
        // When every value of the index is in range, no check is needed.
        if !is && lo == 0 && iw < 63 && (1u64 << iw) <= info.depth() {
            return Some(self.g().u64(1, 1, sp));
        }
        let k = iw.max(64 - hi.unsigned_abs().leading_zeros() + 2) + 1;
        let g = self.g();
        let ixk = g.resize(ix, k, is, sp);
        let l = g.konst(APInt::from_i64(lo, nz(k)), sp);
        let h = g.konst(APInt::from_i64(hi, nz(k)), sp);
        let a = g.icmp(Pred::Sge, ixk, l, sp);
        let b = g.icmp(Pred::Sle, ixk, h, sp);
        Some(g.and2(a, b, sp))
    }

    // ---------------------------------------------------------------------
    // Continuous assignments
    // ---------------------------------------------------------------------

    fn cont_assign(&mut self, lhs: &Expr, rhs: &Expr, sp: Span, scope: ScopeId) {
        let Some(t) = self.lvalue(lhs, scope) else {
            return;
        };
        let w = self.ltarget_width(&t);
        let Some(val) = self.lower_assign(rhs, scope, w) else {
            return;
        };
        self.assign_whole(t, val, sp);
    }

    /// A continuous driver: every target must be a whole variable.
    fn assign_whole(&mut self, t: LTarget, val: NodeId, sp: Span) {
        match t {
            LTarget::Var {
                var, select: None, ..
            } => self.set_driver(var, Driver::Comb(val), sp),
            LTarget::Var { var, .. } => {
                let name = self.spec.var(var).name.clone();
                self.err(
                    100,
                    sp,
                    format!("unsupported SystemVerilog construct: continuous assignment to part of '{name}'"),
                );
            }
            LTarget::MemElem { array, .. } => {
                let name = self.arrays[array].name.clone();
                self.err(
                    501,
                    sp,
                    format!("memory '{name}' must be written in a clocked process"),
                );
            }
            LTarget::Concat(parts) => {
                let mut hi = self.spec.graph.width(val);
                for p in parts {
                    let pw = self.ltarget_width(&p);
                    hi -= pw;
                    let slice = self.g().extract(val, hi, pw, sp);
                    self.assign_whole(p, slice, sp);
                }
            }
        }
    }

    fn set_driver(&mut self, var: VarId, d: Driver, sp: Span) {
        let v = self.spec.var_mut(var);
        if v.driver != Driver::None {
            let name = v.name.clone();
            let first = v.driver_span;
            let mut diag = Diagnostic::error(301, sp, format!("'{name}' has more than one driver"));
            if first.is_known() {
                diag = diag.with_note(format!("first driver at line {}", first.line));
            }
            if matches!(v.driver, Driver::Input) {
                diag = Diagnostic::error(301, sp, format!("input port '{name}' cannot be driven"));
            }
            self.diags.push(diag);
            return;
        }
        v.driver = d;
        v.driver_span = sp;
    }

    // ---------------------------------------------------------------------
    // Processes
    // ---------------------------------------------------------------------

    fn always(&mut self, a: &'a Always, scope: ScopeId) {
        let t = self.g().u64(1, 1, a.span);
        let env = Env {
            vals: BTreeMap::new(),
            cond: t,
        };
        let mut targets = HashSet::new();
        let mut blocking = HashSet::new();
        let mut nonblocking = HashSet::new();
        self.scan_targets(
            &a.body,
            scope,
            &mut targets,
            &mut blocking,
            &mut nonblocking,
        );
        match a.kind {
            AlwaysKind::Comb => {
                self.proc = Some(Proc {
                    kind: ProcKind::Comb,
                    id: self.construct,
                    env,
                    clock: None,
                    blocking,
                    nonblocking,
                    targets,
                    mem_writes: Vec::new(),
                    reset: None,
                });
                self.stmt(&a.body, scope);
                let p = self.proc.take().expect("proc");
                for (v, val) in p.env.vals {
                    if self.spec.var(v).local {
                        continue;
                    }
                    if !val.mask.iter().all(|b| *b) {
                        let name = self.spec.var(v).name.clone();
                        self.err(
                            304,
                            a.span,
                            format!("inferred latch: '{name}' is not assigned on every path through the process"),
                        );
                        continue;
                    }
                    self.set_driver(v, Driver::Comb(val.node), a.span);
                }
            }
            AlwaysKind::Ff => self.ff(a, scope, env, targets, blocking, nonblocking),
        }
    }

    fn scan_targets(
        &mut self,
        s: &Stmt,
        scope: ScopeId,
        targets: &mut HashSet<VarId>,
        blocking: &mut HashSet<VarId>,
        nonblocking: &mut HashSet<VarId>,
    ) {
        match s {
            Stmt::Block { stmts, .. } => {
                for st in stmts {
                    self.scan_targets(st, scope, targets, blocking, nonblocking);
                }
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                self.scan_targets(then, scope, targets, blocking, nonblocking);
                if let Some(o) = otherwise {
                    self.scan_targets(o, scope, targets, blocking, nonblocking);
                }
            }
            Stmt::Case { items, default, .. } => {
                for it in items {
                    self.scan_targets(&it.body, scope, targets, blocking, nonblocking);
                }
                if let Some(d) = default {
                    self.scan_targets(d, scope, targets, blocking, nonblocking);
                }
            }
            Stmt::Blocking { lhs, .. } | Stmt::Nonblocking { lhs, .. } => {
                let mut vs = Vec::new();
                self.lhs_vars(lhs, scope, &mut vs);
                for v in vs {
                    targets.insert(v);
                    if matches!(s, Stmt::Blocking { .. }) {
                        blocking.insert(v);
                    } else {
                        nonblocking.insert(v);
                    }
                }
            }
            Stmt::Null => {}
        }
    }

    /// Variables an lvalue names (without lowering anything). Block-local
    /// declarations are not visible here; they are handled as temporaries.
    fn lhs_vars(&mut self, e: &Expr, scope: ScopeId, out: &mut Vec<VarId>) {
        match &e.kind {
            ExprKind::Ident(n) => {
                if let Some(Sym::Var(v, _)) = self.lookup_sym(scope, n) {
                    out.push(v);
                }
            }
            ExprKind::Concat(ps) => {
                for p in ps {
                    self.lhs_vars(p, scope, out);
                }
            }
            ExprKind::Index(b, idx) => {
                if let Some(a) = self.array_of(b, scope) {
                    if let ArrayKind::Regs(elems) = self.arrays[a].kind.clone()
                        && let Some(c) = self.try_const(idx, scope)
                        && let Some(pos) = self.arrays[a].position(const_i64(&c))
                    {
                        out.push(elems[pos as usize]);
                    }
                } else {
                    self.lhs_vars(b, scope, out);
                }
            }
            ExprKind::Part(b, ..) | ExprKind::IndexedPart { base: b, .. } => {
                self.lhs_vars(b, scope, out)
            }
            _ => {}
        }
    }

    fn proc_mut(&mut self) -> &mut Proc {
        self.proc.as_mut().expect("in a process")
    }

    fn stmt(&mut self, s: &Stmt, scope: ScopeId) {
        match s {
            Stmt::Null => {}
            Stmt::Block { decls, stmts, span } => {
                let mut sc = scope;
                if !decls.is_empty() {
                    let prefix = self.scopes[scope.0].prefix.clone();
                    sc = self.new_scope(scope, prefix);
                    for d in decls {
                        if d.init.is_some() {
                            self.err(
                                120,
                                d.span,
                                format!("initial value of variable '{}' is not supported", d.name),
                            );
                        }
                        let Some(ty) = self.resolve_type(&d.ty, sc) else {
                            continue;
                        };
                        let v = self.new_var(&d.name, ty, d.span, sc);
                        self.spec.var_mut(v).local = true;
                        let p = self.proc_mut();
                        p.blocking.insert(v);
                    }
                }
                let _ = span;
                for st in stmts {
                    self.stmt(st, sc);
                }
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                span,
            } => {
                let Some((c, _)) = self.lower_self(cond, scope, Use::Operand) else {
                    return;
                };
                let c = self.g().to_bool(c, *span);
                let base = self.proc_mut().env.clone();
                let nc = self.g().not(c, *span);
                let then_env = self.branch(&base, c, then, scope);
                let else_env = match otherwise {
                    Some(o) => self.branch(&base, nc, o, scope),
                    None => base.clone(),
                };
                let merged = self.merge(c, &then_env, &else_env, base.cond, *span);
                self.proc_mut().env = merged;
            }
            Stmt::Case {
                kind,
                expr,
                items,
                default,
                span,
            } => self.case(*kind, expr, items, default.as_deref(), *span, scope),
            Stmt::Blocking { lhs, rhs, span } => {
                if self.proc.as_ref().map(|p| p.kind) == Some(ProcKind::Seq) {
                    let mut vs = Vec::new();
                    self.lhs_vars(lhs, scope, &mut vs);
                    for v in vs {
                        if self
                            .proc
                            .as_ref()
                            .is_some_and(|p| p.nonblocking.contains(&v))
                        {
                            let name = self.spec.var(v).name.clone();
                            self.err(
                                307,
                                *span,
                                format!(
                                    "'{name}' is assigned with both '=' and '<=' in one process"
                                ),
                            );
                            return;
                        }
                        if !self.spec.var(v).local {
                            let id = self.proc.as_ref().expect("proc").id;
                            self.seq_temps.insert(v, id);
                        }
                    }
                }
                self.assign_stmt(lhs, rhs, *span, scope, false);
            }
            Stmt::Nonblocking { lhs, rhs, span } => {
                if self.proc.as_ref().map(|p| p.kind) == Some(ProcKind::Comb) {
                    self.err(
                        306,
                        *span,
                        "nonblocking assignment in a combinational process",
                    );
                    return;
                }
                self.assign_stmt(lhs, rhs, *span, scope, true);
            }
        }
    }

    /// Run `s` from `base` with the path condition and-ed with `c`.
    fn branch(&mut self, base: &Env, c: NodeId, s: &Stmt, scope: ScopeId) -> Env {
        let mut env = base.clone();
        env.cond = self.g().and2(base.cond, c, Span::UNKNOWN);
        self.proc_mut().env = env;
        self.stmt(s, scope);
        std::mem::replace(&mut self.proc_mut().env, base.clone())
    }

    /// The value of `v` on a path that did not assign it.
    fn unassigned(&mut self, v: VarId, sp: Span) -> Val {
        let w = self.types[v.0 as usize].width;
        let node = self.spec.graph.var(v, w, sp);
        Val {
            node,
            mask: vec![false; w as usize],
            read: None,
            sel: None,
        }
    }

    fn merge(&mut self, c: NodeId, t: &Env, f: &Env, cond: NodeId, sp: Span) -> Env {
        let keys: Vec<VarId> = t
            .vals
            .keys()
            .chain(f.vals.keys())
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut vals = BTreeMap::new();
        for v in keys {
            let tv = t
                .vals
                .get(&v)
                .cloned()
                .unwrap_or_else(|| self.unassigned(v, sp));
            let fv = f
                .vals
                .get(&v)
                .cloned()
                .unwrap_or_else(|| self.unassigned(v, sp));
            let node = self.g().mux(c, tv.node, fv.node, sp);
            let mask = tv
                .mask
                .iter()
                .zip(&fv.mask)
                .map(|(a, b)| *a && *b)
                .collect();
            let read = match (tv.read, fv.read) {
                (Some(a), Some(b)) if a != b => {
                    let name = self.spec.var(v).name.clone();
                    self.err(
                        503,
                        sp,
                        format!("'{name}' is assigned from two different memory reads; v1 supports one read port per register"),
                    );
                    Some(a)
                }
                (a, b) => a.or(b),
            };
            let sel = if read.is_some() {
                let zero = self.g().zero(1, sp);
                let ts = tv.sel.unwrap_or(zero);
                let fs = fv.sel.unwrap_or(zero);
                Some(self.g().mux(c, ts, fs, sp))
            } else {
                None
            };
            vals.insert(
                v,
                Val {
                    node,
                    mask,
                    read,
                    sel,
                },
            );
        }
        Env { vals, cond }
    }

    fn case(
        &mut self,
        kind: CaseKind,
        expr: &Expr,
        items: &[CaseItem],
        default: Option<&Stmt>,
        sp: Span,
        scope: ScopeId,
    ) {
        // All case expressions and labels are extended to the widest (§12.5).
        let Some((mut w, mut signed)) = self.ty(expr, scope) else {
            return;
        };
        for it in items {
            for l in &it.labels {
                let Some((lw, ls)) = self.ty(l, scope) else {
                    return;
                };
                w = w.max(lw);
                signed &= ls;
            }
        }
        let Some(x) = self.lower(expr, scope, w, signed, Use::Operand) else {
            return;
        };
        let base = self.proc_mut().env.clone();
        let mut matches = Vec::new();
        for it in items {
            let mut any: Option<NodeId> = None;
            for l in &it.labels {
                let Some(m) = self.case_label(kind, x, l, w, signed, scope) else {
                    return;
                };
                any = Some(match any {
                    None => m,
                    Some(a) => self.g().or2(a, m, sp),
                });
            }
            matches.push(any.expect("case item has a label"));
        }
        // Path conditions: item k runs when it matches and no earlier one did.
        let mut envs = Vec::new();
        let mut prior: Option<NodeId> = None;
        for (k, it) in items.iter().enumerate() {
            let m = matches[k];
            let eff = match prior {
                None => m,
                Some(p) => {
                    let np = self.g().not(p, sp);
                    self.g().and2(m, np, sp)
                }
            };
            envs.push(self.branch(&base, eff, &it.body, scope));
            prior = Some(match prior {
                None => m,
                Some(p) => self.g().or2(p, m, sp),
            });
        }
        let mut acc = match default {
            Some(d) => {
                let none = match prior {
                    Some(p) => self.g().not(p, sp),
                    None => self.g().u64(1, 1, sp),
                };
                self.branch(&base, none, d, scope)
            }
            None => base.clone(),
        };
        let mut last = items.len();
        // Without a default, a case whose constant labels cover every value
        // of the case expression has no "no match" path: the last item is
        // the fallthrough (an FSM over every enum label, for example).
        if default.is_none() && !items.is_empty() && self.case_covers(kind, items, w, signed, scope)
        {
            last -= 1;
            acc = envs[last].clone();
        }
        for k in (0..last).rev() {
            acc = self.merge(matches[k], &envs[k], &acc, base.cond, sp);
        }
        self.proc_mut().env = acc;
    }

    /// Do the constant labels of a case without wildcards cover all `2^w`
    /// values? Checked for case expressions of at most 16 bits.
    fn case_covers(
        &mut self,
        kind: CaseKind,
        items: &[CaseItem],
        w: u32,
        s: bool,
        scope: ScopeId,
    ) -> bool {
        if w > 16 {
            return false;
        }
        let mut seen = vec![false; 1usize << w];
        for it in items {
            for l in &it.labels {
                if kind != CaseKind::Case
                    && let ExprKind::Literal(lit) = &l.kind
                    && lit.has_xz()
                {
                    return false;
                }
                let Some(c) = self.try_const(l, scope) else {
                    return false;
                };
                let v = if s && c.signed {
                    c.value.sext(nz(w))
                } else {
                    c.value.zext(nz(w))
                };
                if let Some(slot) = to_u64_checked(&v).and_then(|i| seen.get_mut(i as usize)) {
                    *slot = true;
                }
            }
        }
        seen.iter().all(|b| *b)
    }

    fn case_label(
        &mut self,
        kind: CaseKind,
        x: NodeId,
        l: &Expr,
        w: u32,
        s: bool,
        scope: ScopeId,
    ) -> R<NodeId> {
        let sp = l.span;
        if let ExprKind::Literal(lit) = &l.kind
            && lit.has_xz()
        {
            let wild: Vec<bool> = match kind {
                CaseKind::Case => {
                    self.err(203, sp, "x/z in a 'case' item; did you mean 'casez'?");
                    return None;
                }
                CaseKind::Casez => {
                    if lit.x_mask.iter().any(|b| *b) {
                        self.err(202, sp, format!("x bits in 'casez' item '{}'", lit.text));
                        return None;
                    }
                    lit.z_mask.clone()
                }
                CaseKind::Casex => lit
                    .x_mask
                    .iter()
                    .zip(&lit.z_mask)
                    .map(|(a, b)| *a || *b)
                    .collect(),
            };
            // Extend the mask like the value: the literal's own extension.
            let mut care: Vec<bool> = wild.iter().map(|b| !b).collect();
            let fill = if lit.signed || wild.last().copied().unwrap_or(false) {
                *care.last().unwrap_or(&true)
            } else {
                true
            };
            care.resize(w as usize, fill);
            care.truncate(w as usize);
            let v = from_bits(&lit.value);
            let g = self.g();
            let vn = g.konst(v, sp);
            let vn = g.resize(vn, w, s && lit.signed, sp);
            let mask = g.konst(from_bits(&care), sp);
            let xm = g.bitwise(0, vec![x, mask], sp);
            let vm = g.bitwise(0, vec![vn, mask], sp);
            return Some(g.icmp(Pred::Eq, xm, vm, sp));
        }
        let y = self.lower(l, scope, w, s, Use::Operand)?;
        Some(self.g().icmp(Pred::Eq, x, y, sp))
    }

    fn assign_stmt(&mut self, lhs: &Expr, rhs: &Expr, sp: Span, scope: ScopeId, nba: bool) {
        // `v <= m[a]`: a synchronous memory read port.
        if nba
            && let ExprKind::Index(mb, idx) = &rhs.kind
            && let Some(a) = self.array_of(mb, scope)
            && let ArrayKind::Mem(mem) = self.arrays[a].kind.clone()
        {
            let Some(t) = self.lvalue(lhs, scope) else {
                return;
            };
            let LTarget::Var {
                var, select: None, ..
            } = t
            else {
                self.err(
                    503,
                    sp,
                    "a memory read must be assigned to a whole variable",
                );
                return;
            };
            let info = self.arrays[a].clone();
            if self.types[var.0 as usize].width != info.elem.width {
                self.err(
                    503,
                    sp,
                    format!(
                        "memory read of '{}' must be assigned to a variable of the element width",
                        info.name
                    ),
                );
                return;
            }
            let Some((ix, is)) = self.lower_self(idx, scope, Use::Operand) else {
                return;
            };
            let addr = self.mem_address(&info, ix, is, sp);
            let clock = self
                .proc
                .as_ref()
                .and_then(|p| p.clock)
                .expect("clocked process");
            let port = PortId(self.spec.mem_ports.len() as u32);
            self.spec.mem_ports.push(MemPort {
                mem,
                clock,
                addr,
                span: sp,
            });
            let w = info.elem.width;
            let old = self.spec.graph.var(var, w, sp);
            let one = self.g().u64(1, 1, sp);
            self.proc_mut().env.vals.insert(
                var,
                Val {
                    node: old,
                    mask: vec![true; w as usize],
                    read: Some(port),
                    sel: Some(one),
                },
            );
            return;
        }
        let Some(t) = self.lvalue(lhs, scope) else {
            return;
        };
        let w = self.ltarget_width(&t);
        let Some(val) = self.lower_assign(rhs, scope, w) else {
            return;
        };
        self.write(t, val, sp, scope, lhs);
    }

    fn write(&mut self, t: LTarget, val: NodeId, sp: Span, scope: ScopeId, lhs: &Expr) {
        match t {
            LTarget::Concat(parts) => {
                let mut hi = self.spec.graph.width(val);
                for p in parts {
                    let pw = self.ltarget_width(&p);
                    hi -= pw;
                    let slice = self.g().extract(val, hi, pw, sp);
                    self.write(p, slice, sp, scope, lhs);
                }
            }
            LTarget::MemElem { mem, array, addr } => {
                let p = self.proc.as_ref().expect("proc");
                if p.kind != ProcKind::Seq {
                    let name = self.arrays[array].name.clone();
                    self.err(
                        501,
                        sp,
                        format!("memory '{name}' must be written in a clocked process"),
                    );
                    return;
                }
                if p.reset.is_some() {
                    let name = self.arrays[array].name.clone();
                    self.err(502, sp, format!("memory '{name}' cannot be reset"));
                    return;
                }
                if p.mem_writes.iter().any(|(m, _)| *m == mem) {
                    let name = self.arrays[array].name.clone();
                    self.err(
                        504,
                        sp,
                        format!("memory '{name}' is written more than once in a process; v1 supports one write port"),
                    );
                    return;
                }
                if !self.spec.mems[mem.0 as usize].writes.is_empty() {
                    let name = self.arrays[array].name.clone();
                    self.err(
                        501,
                        sp,
                        format!("memory '{name}' is written by more than one process"),
                    );
                    return;
                }
                let p = self.proc.as_ref().expect("proc");
                let info = self.arrays[array].clone();
                let mut enable = p.env.cond;
                let clock = p.clock.expect("clock");
                // Writes outside the address range have no effect.
                if let ExprKind::Index(_, idx) = &lhs.kind
                    && let Some(ok) = self.mem_in_range(&info, idx, scope, sp)
                {
                    enable = self.g().and2(enable, ok, sp);
                }
                self.proc_mut().mem_writes.push((mem, sp));
                self.spec.mems[mem.0 as usize].writes.push(MemWrite {
                    clock,
                    addr,
                    data: val,
                    enable,
                    span: sp,
                });
            }
            LTarget::Var { var, ty, select } => {
                let w = ty.width;
                let cur = match self.proc_mut().env.vals.get(&var) {
                    Some(v) => v.clone(),
                    None => self.unassigned(var, sp),
                };
                let new = match select {
                    None => Val {
                        node: val,
                        mask: vec![true; w as usize],
                        read: None,
                        sel: None,
                    },
                    Some(LSelect::Const { lo, width }) => {
                        let mut parts = Vec::new();
                        let g = self.g();
                        if lo + width < w {
                            parts.push(g.extract(cur.node, lo + width, w - lo - width, sp));
                        }
                        parts.push(val);
                        if lo > 0 {
                            parts.push(g.extract(cur.node, 0, lo, sp));
                        }
                        let node = g.concat(parts, sp);
                        let mut mask = cur.mask.clone();
                        for b in mask.iter_mut().skip(lo as usize).take(width as usize) {
                            *b = true;
                        }
                        Val {
                            node,
                            mask,
                            read: None,
                            sel: None,
                        }
                    }
                    Some(LSelect::Dynamic {
                        offset,
                        valid,
                        width,
                    }) => {
                        // new = (cur & ~sel) | ((val << off) & sel), sel = ones(width) << off
                        let g = self.g();
                        let amt = g.shift_amount(offset, w, sp);
                        let ones = g.ones(width, sp);
                        let ones = g.resize(ones, w, false, sp);
                        let selm = g.binary(Op::Shl, ones, amt, sp);
                        let zero = g.zero(w, sp);
                        let selm = g.mux(valid, selm, zero, sp);
                        let v = g.resize(val, w, false, sp);
                        let vs = g.binary(Op::Shl, v, amt, sp);
                        let keep = g.not(selm, sp);
                        let a = g.bitwise(0, vec![cur.node, keep], sp);
                        let b = g.bitwise(0, vec![vs, selm], sp);
                        let node = g.bitwise(1, vec![a, b], sp);
                        Val {
                            node,
                            mask: cur.mask.clone(),
                            read: None,
                            sel: None,
                        }
                    }
                };
                self.proc_mut().env.vals.insert(var, new);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Sequential processes and resets
    // ---------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn ff(
        &mut self,
        a: &'a Always,
        scope: ScopeId,
        env: Env,
        targets: HashSet<VarId>,
        blocking: HashSet<VarId>,
        nonblocking: HashSet<VarId>,
    ) {
        let lookup_var = |e: &Self, name: &str, sp: Span| -> Result<VarId, (u16, Span, String)> {
            match e.lookup_sym(scope, name) {
                Some(Sym::Var(v, _)) => Ok(v),
                _ => Err((107, sp, format!("'{name}' is not declared"))),
            }
        };
        // Find the reset test, if any.
        let (top_if, top_if_span) = match single_if(&a.body) {
            Some((c, t, o, s)) => (Some((c, t, o)), s),
            None => (None, a.span),
        };
        let mut clock_ev = &a.events[0];
        let mut reset: Option<(VarId, bool, bool)> = None; // (var, active_low, async)
        let mut branches: Option<(&Stmt, Option<&Stmt>)> = None;
        if a.events.len() == 2 {
            let Some((cond, then, otherwise)) = top_if else {
                self.err(
                    105,
                    a.span,
                    "a process with two edges must begin with 'if' testing the reset",
                );
                return;
            };
            let Some((name, active_low)) = reset_test(cond) else {
                self.err(
                    105,
                    cond.span,
                    "the reset test must be 'r', '!r', '~r', 'r == 0' or 'r == 1'",
                );
                return;
            };
            let Some(rev) = a.events.iter().find(|e| e.signal == name) else {
                self.err(
                    105,
                    cond.span,
                    format!("'{name}' is tested as the reset but is not in the event control"),
                );
                return;
            };
            clock_ev = a
                .events
                .iter()
                .find(|e| e.signal != name)
                .unwrap_or(&a.events[0]);
            if (rev.edge == Edge::Neg) != active_low {
                let (edge, test) = if rev.edge == Edge::Neg {
                    ("active low (negedge)", "active high")
                } else {
                    ("active high (posedge)", "active low")
                };
                self.err(
                    406,
                    cond.span,
                    format!("reset '{name}' is {edge} but tested {test}"),
                );
                return;
            }
            let rv = match lookup_var(self, &name, rev.span) {
                Ok(v) => v,
                Err((c, s, m)) => return self.err(c, s, m),
            };
            reset = Some((rv, active_low, true));
            branches = Some((then, otherwise));
        } else if let Some(sr) = self.sync_reset
            && let Some((cond, then, otherwise)) = top_if
            && let Some((name, active_low)) = reset_test(cond)
            && name == sr.port
        {
            if active_low != sr.active_low {
                self.err(
                    406,
                    cond.span,
                    format!(
                        "declared reset '{name}' is {} but tested {}",
                        if sr.active_low {
                            "active low"
                        } else {
                            "active high"
                        },
                        if active_low {
                            "active low"
                        } else {
                            "active high"
                        }
                    ),
                );
                return;
            }
            let rv = match lookup_var(self, &name, top_if_span) {
                Ok(v) => v,
                Err((c, s, m)) => return self.err(c, s, m),
            };
            reset = Some((rv, active_low, false));
            branches = Some((then, otherwise));
        }
        if clock_ev.edge == Edge::Neg {
            self.err(
                403,
                clock_ev.span,
                format!(
                    "falling-edge clock '{}' is not supported in v1",
                    clock_ev.signal
                ),
            );
            return;
        }
        let clock = match lookup_var(self, &clock_ev.signal, clock_ev.span) {
            Ok(v) => v,
            Err((c, s, m)) => return self.err(c, s, m),
        };
        {
            let cv = self.spec.var_mut(clock);
            if cv.clock_use.is_none() {
                cv.clock_use = Some(clock_ev.span);
            }
        }
        if let Some((rv, _, _)) = reset {
            let r = self.spec.var_mut(rv);
            if r.reset_use.is_none() {
                r.reset_use = Some(a.span);
            }
        }
        self.proc = Some(Proc {
            kind: ProcKind::Seq,
            id: self.construct,
            env: env.clone(),
            clock: Some(clock),
            blocking,
            nonblocking: nonblocking.clone(),
            targets,
            mem_writes: Vec::new(),
            reset: None,
        });

        let (reset_env, clocked_env) = match (reset, branches) {
            (Some((rv, _, _)), Some((then, otherwise))) => {
                // Reset branch: only constants.
                self.proc_mut().reset = Some(rv);
                self.stmt(then, scope);
                let renv = std::mem::replace(&mut self.proc_mut().env, env.clone());
                if let Some(o) = otherwise {
                    self.stmt(o, scope);
                }
                let cenv = std::mem::replace(&mut self.proc_mut().env, env.clone());
                (Some(renv), cenv)
            }
            _ => {
                self.stmt(&a.body, scope);
                let cenv = std::mem::replace(&mut self.proc_mut().env, env.clone());
                (None, cenv)
            }
        };
        let p = self.proc.take().expect("proc");

        let mut regs: Vec<VarId> = clocked_env.vals.keys().copied().collect();
        if let Some(r) = &reset_env {
            regs.extend(r.vals.keys().copied());
        }
        regs.sort();
        regs.dedup();
        for v in regs {
            if self.spec.var(v).local || p.blocking.contains(&v) {
                continue;
            }
            let w = self.types[v.0 as usize].width;
            let name = self.spec.var(v).name.clone();
            let cval = clocked_env.vals.get(&v).cloned();
            let rreg = match (&reset, &reset_env) {
                (Some((rv, active_low, is_async)), Some(renv)) => match renv.vals.get(&v) {
                    Some(rval) => {
                        if !rval.mask.iter().all(|b| *b)
                            || self.spec.graph.as_const(rval.node).is_none()
                        {
                            self.err(
                                407,
                                a.span,
                                format!("reset value of '{name}' is not a constant"),
                            );
                            continue;
                        }
                        Some(RegReset {
                            reset: *rv,
                            is_async: *is_async,
                            active_low: *active_low,
                            value: rval.node,
                        })
                    }
                    None => {
                        let rname = self.spec.var(*rv).name.clone();
                        self.diags.push(
                            Diagnostic::error(
                                412,
                                a.span,
                                format!("register '{name}' is not reset, but its process has reset '{rname}'"),
                            )
                            .with_note(
                                "it keeps its value during reset, which needs the reset as data (decision D1 in docs/frontend_subset.md); reset it, or move it to a process without the reset",
                            ),
                        );
                        continue;
                    }
                },
                _ => None,
            };
            match cval {
                Some(Val {
                    read: Some(port),
                    sel,
                    node,
                    ..
                }) => {
                    if rreg.is_some() {
                        self.err(
                            505,
                            a.span,
                            format!("'{name}' is assigned from a memory read and is also reset; this is not supported in v1"),
                        );
                        continue;
                    }
                    // v(t+1) = sel(t) ? mem(t)[addr(t)] : other(t), built from
                    // a read port and two registers (decision D3, option 1).
                    let sel = sel.expect("sel");
                    let sel_reg =
                        self.add_var(format!("{name}$rd_sel"), TypeInfo::simple(1, false), a.span);
                    let hold_reg = self.add_var(
                        format!("{name}$rd_hold"),
                        self.types[v.0 as usize].clone(),
                        a.span,
                    );
                    self.spec.var_mut(sel_reg).driver = Driver::Reg(Reg {
                        clock,
                        next: sel,
                        reset: None,
                    });
                    self.spec.var_mut(hold_reg).driver = Driver::Reg(Reg {
                        clock,
                        next: node,
                        reset: None,
                    });
                    let g = self.g();
                    let s = g.var(sel_reg, 1, a.span);
                    let r = g.mem_read(port, w, a.span);
                    let h = g.var(hold_reg, w, a.span);
                    let out = g.mux(s, r, h, a.span);
                    self.set_driver(v, Driver::Comb(out), a.span);
                }
                _ => {
                    let next = match cval {
                        Some(val) => val.node,
                        None => self.spec.graph.var(v, w, a.span),
                    };
                    self.set_driver(
                        v,
                        Driver::Reg(Reg {
                            clock,
                            next,
                            reset: rreg,
                        }),
                        a.span,
                    );
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Instances
    // ---------------------------------------------------------------------

    fn instance(&mut self, inst: &'a Instance, scope: ScopeId) {
        let Some(child) = self.lookup.module(&inst.module) else {
            self.err(
                604,
                inst.span,
                format!("module '{}' is not defined", inst.module),
            );
            return;
        };
        // Parameter overrides, evaluated here.
        let overridable: Vec<&ParamDecl> = child.params.iter().filter(|p| !p.local).collect();
        let mut overrides: Vec<(String, ConstVal)> = Vec::new();
        match &inst.params {
            ParamOverrides::None => {}
            ParamOverrides::Ordered(es) => {
                if es.len() > overridable.len() {
                    self.err(
                        601,
                        inst.span,
                        format!(
                            "instance '{}' overrides {} parameters, but '{}' has {}",
                            inst.name,
                            es.len(),
                            inst.module,
                            overridable.len()
                        ),
                    );
                    return;
                }
                for (e, p) in es.iter().zip(&overridable) {
                    let Some(v) = self.const_eval(e, scope) else {
                        return;
                    };
                    overrides.push((p.name.clone(), v));
                }
            }
            ParamOverrides::Named(ns) => {
                for (n, e, sp) in ns {
                    if !overridable.iter().any(|p| &p.name == n) {
                        self.err(
                            601,
                            *sp,
                            format!(
                                "module '{}' has no parameter '{n}' to override",
                                inst.module
                            ),
                        );
                        return;
                    }
                    if let Some(e) = e {
                        let Some(v) = self.const_eval(e, scope) else {
                            return;
                        };
                        overrides.push((n.clone(), v));
                    }
                }
            }
        }
        let ports = match header_ports(child, &overrides, self.lookup) {
            Ok(p) => p,
            Err(ds) => {
                // The child's own elaboration reports these.
                let _ = ds;
                return;
            }
        };
        // Map connections to ports.
        let mut conns: Vec<(String, Option<Expr>, Span)> = Vec::new();
        match &inst.conns {
            PortConns::Ordered(os) => {
                if os.len() > ports.len() {
                    self.err(
                        100,
                        inst.span,
                        format!(
                            "instance '{}' has {} connections, but '{}' has {} ports",
                            inst.name,
                            os.len(),
                            inst.module,
                            ports.len()
                        ),
                    );
                    return;
                }
                for (i, (e, sp)) in os.iter().enumerate() {
                    conns.push((ports[i].0.clone(), e.clone(), *sp));
                }
            }
            PortConns::Named(ns) => {
                for nc in ns {
                    if !ports.iter().any(|p| p.0 == nc.port) {
                        self.err(
                            100,
                            nc.span,
                            format!("module '{}' has no port '{}'", inst.module, nc.port),
                        );
                        continue;
                    }
                    if conns.iter().any(|c| c.0 == nc.port) {
                        self.err(
                            100,
                            nc.span,
                            format!("port '{}' is connected more than once", nc.port),
                        );
                        continue;
                    }
                    let e = match &nc.expr {
                        ConnExpr::Expr(e) => Some(e.clone()),
                        ConnExpr::Empty => None,
                        ConnExpr::Implicit => Some(Expr {
                            kind: ExprKind::Ident(nc.port.clone()),
                            span: nc.span,
                        }),
                    };
                    conns.push((nc.port.clone(), e, nc.span));
                }
            }
        }
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for (pname, dir, pw, _ps) in &ports {
            let conn = conns.iter().find(|c| &c.0 == pname);
            let expr = conn.and_then(|c| c.1.as_ref());
            let csp = conn.map_or(inst.span, |c| c.2);
            match dir {
                Dir::In => {
                    let Some(e) = expr else {
                        self.err(
                            606,
                            csp,
                            format!(
                                "input port '{pname}' of instance '{}' is not connected",
                                inst.name
                            ),
                        );
                        continue;
                    };
                    // A bare name may carry a clock or a reset: do not count
                    // it as a data read until the child's port kind is known.
                    if let ExprKind::Ident(n) = &e.kind
                        && let Some(Sym::Var(v, t)) = self.lookup_sym(scope, n)
                        && t.width == *pw
                    {
                        let node = self.spec.graph.var(v, *pw, e.span);
                        self.readers.entry(v).or_default().insert(self.construct);
                        inputs.push(InstConn {
                            port: pname.clone(),
                            node,
                            bare: Some(v),
                            span: e.span,
                        });
                        continue;
                    }
                    let Some(node) = self.lower_assign(e, scope, *pw) else {
                        continue;
                    };
                    inputs.push(InstConn {
                        port: pname.clone(),
                        node,
                        bare: None,
                        span: e.span,
                    });
                }
                Dir::Out => {
                    let Some(e) = expr else {
                        continue;
                    };
                    let Some(t) = self.lvalue(e, scope) else {
                        continue;
                    };
                    match t {
                        LTarget::Var {
                            var, select: None, ..
                        } => {
                            outputs.push((pname.clone(), var));
                        }
                        _ => {
                            self.err(
                                100,
                                e.span,
                                format!("unsupported SystemVerilog construct: output port '{pname}' connected to a part-select or concatenation"),
                            );
                        }
                    }
                }
            }
        }
        let inst_index = self.spec.insts.len();
        for (pname, var) in &outputs {
            self.set_driver(
                *var,
                Driver::InstOut {
                    inst: inst_index,
                    port: pname.clone(),
                },
                inst.span,
            );
        }
        let key = spec_key(&inst.module, &overrides);
        let req = self.children.len();
        self.children.push(ChildRequest {
            module: inst.module.clone(),
            overrides,
            key,
        });
        let prefix = self.scopes[scope.0].prefix.clone();
        self.spec.insts.push(Inst {
            name: format!("{prefix}{}", inst.name),
            module: inst.module.clone(),
            spec: req,
            inputs,
            outputs,
            span: inst.span,
        });
    }

    /// FE307: a module-level variable assigned with `=` in a sequential
    /// process is a temporary, and must not be read anywhere else.
    fn check_temps(&mut self) {
        let mut temps: Vec<(VarId, usize)> = self.seq_temps.iter().map(|(v, p)| (*v, *p)).collect();
        temps.sort();
        for (v, p) in temps {
            let others = self
                .readers
                .get(&v)
                .is_some_and(|r| r.iter().any(|c| *c != p));
            let is_port = self.spec.ports.iter().any(|pt| pt.var == v);
            if others || is_port {
                let var = self.spec.var(v);
                let name = var.name.clone();
                let sp = var.data_read.unwrap_or(var.span);
                self.err(
                    307,
                    sp,
                    format!("blocking assignment to '{name}' in a sequential process; '{name}' is read outside it"),
                );
            }
        }
    }
}

/// The body is one `if` (possibly inside `begin ... end`).
fn single_if(s: &Stmt) -> Option<(&Expr, &Stmt, Option<&Stmt>, Span)> {
    match s {
        Stmt::If {
            cond,
            then,
            otherwise,
            span,
        } => Some((cond, then, otherwise.as_deref(), *span)),
        Stmt::Block { decls, stmts, .. } if decls.is_empty() && stmts.len() == 1 => {
            single_if(&stmts[0])
        }
        _ => None,
    }
}

/// `r`, `!r`, `~r`, `r == 0`, `r == 1`, `r != 0`, `r != 1`: the signal and
/// whether the test is active low.
fn reset_test(e: &Expr) -> Option<(String, bool)> {
    match &e.kind {
        ExprKind::Ident(n) => Some((n.clone(), false)),
        ExprKind::Unary(UnaryOp::LogNot | UnaryOp::Not, a) => match &a.kind {
            ExprKind::Ident(n) => Some((n.clone(), true)),
            _ => None,
        },
        ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => {
            let (ExprKind::Ident(n), ExprKind::Literal(l)) = (&a.kind, &b.kind) else {
                return None;
            };
            if l.has_xz() || l.value.iter().skip(1).any(|b| *b) {
                return None;
            }
            let one = l.value[0];
            let active_high = (*op == BinaryOp::Eq) == one;
            Some((n.clone(), !active_high))
        }
        _ => None,
    }
}

fn expr_name(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Ident(n) => n.clone(),
        ExprKind::Index(b, _) => format!("{}[..]", expr_name(b)),
        _ => "expression".to_string(),
    }
}

/// Ceiling of log2, with clog2(0) = clog2(1) = 0.
pub fn clog2(n: u64) -> u32 {
    if n <= 1 {
        0
    } else {
        64 - (n - 1).leading_zeros()
    }
}

fn const_i64(c: &ConstVal) -> i64 {
    if c.signed {
        to_i64_checked(&c.value).unwrap_or(i64::MAX)
    } else {
        to_u64_checked(&c.value)
            .and_then(|u| i64::try_from(u).ok())
            .unwrap_or(i64::MAX)
    }
}

/// Resize a constant as an assignment would: sign-extend if it is signed.
fn resize_const(c: &ConstVal, w: u32) -> APInt {
    if c.signed {
        c.value.sext(nz(w))
    } else {
        c.value.zext(nz(w))
    }
}
