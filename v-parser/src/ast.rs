//! Parser-independent syntax tree for the accepted Verilog/SystemVerilog subset.
//!
//! [`crate::syntax`] builds it from the `sv-parser` concrete syntax tree, one
//! file at a time and in parallel. Everything after parsing works on this tree,
//! so the choice of parser (issue 002) stays behind one module.
//!
//! The tree is plain data: it is `Send + Sync`, holds no parser or pliron
//! handles, and every node has a [`Span`] in the original source file.
//!
//! Constructs outside the subset are not represented. The converter reports
//! them as diagnostics (see `docs/frontend_subset.md`, "Rejected constructs")
//! and leaves them out of the tree.

use crate::plan::SourceSpan as Span;

/// One source file after conversion.
#[derive(Debug, Clone, Default)]
pub struct FileAst {
    pub modules: Vec<Module>,
}

/// A module definition with an ANSI header.
#[derive(Debug, Clone)]
pub struct Module {
    pub name: String,
    pub span: Span,
    /// Header parameters, `#(parameter ... )`, in declaration order. These are
    /// the ones an instance may override, by name or by position.
    pub params: Vec<ParamDecl>,
    pub ports: Vec<PortDecl>,
    pub items: Vec<Item>,
}

impl Module {
    /// Names of every module instantiated anywhere in the body, generate
    /// blocks included, in source order and without duplicates.
    pub fn instantiated_modules(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_instances(&self.items, &mut out);
        out
    }
}

fn collect_instances(items: &[Item], out: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Instance(inst) => {
                if !out.contains(&inst.module) {
                    out.push(inst.module.clone());
                }
            }
            Item::GenFor(g) => collect_instances(&g.body.items, out),
            Item::GenIf(g) => {
                for (_, block) in &g.arms {
                    collect_instances(&block.items, out);
                }
                if let Some(block) = &g.otherwise {
                    collect_instances(&block.items, out);
                }
            }
            Item::GenCase(g) => {
                for (_, block) in &g.arms {
                    collect_instances(&block.items, out);
                }
                if let Some(block) = &g.default {
                    collect_instances(&block.items, out);
                }
            }
            Item::GenBlock(block) => collect_instances(&block.items, out),
            _ => {}
        }
    }
}

/// `parameter` or `localparam`.
#[derive(Debug, Clone)]
pub struct ParamDecl {
    pub name: String,
    pub local: bool,
    /// `None` for an untyped parameter: its type is the type of its value.
    pub ty: Option<DataType>,
    pub value: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortDir {
    Input,
    Output,
}

#[derive(Debug, Clone)]
pub struct PortDecl {
    pub name: String,
    pub dir: PortDir,
    pub ty: DataType,
    pub span: Span,
}

/// A packed data type.
#[derive(Debug, Clone)]
pub struct DataType {
    pub kind: TypeKind,
    /// Explicit `signed` / `unsigned`; `None` takes the kind's default.
    pub signing: Option<bool>,
    /// Packed dimensions, outermost first. v1 accepts at most one.
    pub packed: Vec<Range>,
    pub span: Span,
}

impl DataType {
    pub fn implicit(span: Span) -> Self {
        DataType {
            kind: TypeKind::Logic,
            signing: None,
            packed: Vec::new(),
            span,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    /// `logic`, `reg`, `wire`, or an implicit type: 1 bit unless ranged.
    Logic,
    /// `bit`: 2-state, same width rules as `logic`.
    Bit,
    /// `int`: 32-bit signed.
    Int,
    /// `integer`: 32-bit signed (treated as 2-state).
    Integer,
    /// A name defined by `typedef`.
    Named(String),
    /// An inline `enum`.
    Enum(Box<EnumType>),
}

#[derive(Debug, Clone)]
pub struct EnumType {
    pub base: Option<DataType>,
    pub labels: Vec<(String, Option<Expr>, Span)>,
}

/// `[msb:lsb]`
#[derive(Debug, Clone)]
pub struct Range {
    pub msb: Expr,
    pub lsb: Expr,
}

/// An unpacked dimension: `[D]` or `[lo:hi]`.
#[derive(Debug, Clone)]
pub enum Unpacked {
    Size(Expr),
    Range(Range),
}

#[derive(Debug, Clone)]
pub enum Item {
    Param(ParamDecl),
    Typedef(Typedef),
    Var(VarDecl),
    Assign(ContAssign),
    Always(Always),
    Instance(Instance),
    GenFor(GenFor),
    GenIf(GenIf),
    GenCase(GenCase),
    /// A bare `begin ... end` generate block.
    GenBlock(GenBlock),
}

#[derive(Debug, Clone)]
pub struct Typedef {
    pub name: String,
    pub ty: DataType,
    pub span: Span,
}

/// A net or variable declaration with one name.
#[derive(Debug, Clone)]
pub struct VarDecl {
    pub name: String,
    pub ty: DataType,
    pub unpacked: Option<Unpacked>,
    /// `wire w = e;` or `logic v = e;` at module level.
    pub init: Option<Expr>,
    /// Declared as a net (`wire`), not a variable. A net's initializer is a
    /// continuous assignment; a variable's is an initial value (FE120).
    pub net: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ContAssign {
    pub lhs: Expr,
    pub rhs: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlwaysKind {
    /// `always_comb`, or `always @*` / `always @(*)`.
    Comb,
    /// `always_ff`, or `always` with an edge event control.
    Ff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Pos,
    Neg,
}

#[derive(Debug, Clone)]
pub struct EdgeEvent {
    pub edge: Edge,
    pub signal: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Always {
    pub kind: AlwaysKind,
    /// Edge events for `Ff`, in source order. Empty for `Comb`.
    pub events: Vec<EdgeEvent>,
    pub body: Stmt,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub module: String,
    pub name: String,
    pub params: ParamOverrides,
    pub conns: PortConns,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ParamOverrides {
    None,
    Ordered(Vec<Expr>),
    Named(Vec<(String, Option<Expr>, Span)>),
}

#[derive(Debug, Clone)]
pub enum PortConns {
    /// `(a, b, , d)`; an empty slot is `None`.
    Ordered(Vec<(Option<Expr>, Span)>),
    /// `.p(e)`, `.p()` or `.p`.
    Named(Vec<NamedConn>),
}

#[derive(Debug, Clone)]
pub struct NamedConn {
    pub port: String,
    pub expr: ConnExpr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ConnExpr {
    /// `.p(e)`
    Expr(Expr),
    /// `.p()`
    Empty,
    /// `.p`: connect to the signal named `p` in the parent.
    Implicit,
}

#[derive(Debug, Clone)]
pub struct GenBlock {
    pub label: Option<String>,
    pub items: Vec<Item>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct GenFor {
    pub genvar: String,
    pub init: Expr,
    pub cond: Expr,
    pub step: GenStep,
    pub body: GenBlock,
    pub span: Span,
}

/// The iteration of a generate loop.
#[derive(Debug, Clone)]
pub enum GenStep {
    /// `i = expr`, `i += expr`, ... (operator text without `=`, empty for `=`)
    Assign(String, Expr),
    /// `i++` / `++i`
    Inc,
    /// `i--` / `--i`
    Dec,
}

#[derive(Debug, Clone)]
pub struct GenIf {
    /// `if` and `else if` arms in order.
    pub arms: Vec<(Expr, GenBlock)>,
    pub otherwise: Option<GenBlock>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct GenCase {
    pub expr: Expr,
    pub arms: Vec<(Vec<Expr>, GenBlock)>,
    pub default: Option<GenBlock>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Block {
        decls: Vec<VarDecl>,
        stmts: Vec<Stmt>,
        span: Span,
    },
    If {
        cond: Expr,
        then: Box<Stmt>,
        otherwise: Option<Box<Stmt>>,
        span: Span,
    },
    Case {
        kind: CaseKind,
        expr: Expr,
        items: Vec<CaseItem>,
        default: Option<Box<Stmt>>,
        span: Span,
    },
    /// `lhs = rhs`
    Blocking {
        lhs: Expr,
        rhs: Expr,
        span: Span,
    },
    /// `lhs <= rhs`
    Nonblocking {
        lhs: Expr,
        rhs: Expr,
        span: Span,
    },
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseKind {
    Case,
    Casez,
    Casex,
}

#[derive(Debug, Clone)]
pub struct CaseItem {
    pub labels: Vec<Expr>,
    pub body: Stmt,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Literal(Literal),
    /// `'0`, `'1`, `'x`, `'z`
    Fill(FillBit),
    Ident(String),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Concat(Vec<Expr>),
    Replicate(Box<Expr>, Vec<Expr>),
    /// `v[i]`
    Index(Box<Expr>, Box<Expr>),
    /// `v[msb:lsb]`
    Part(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `v[base +: width]` (`up`) or `v[base -: width]`
    IndexedPart {
        base: Box<Expr>,
        start: Box<Expr>,
        width: Box<Expr>,
        up: bool,
    },
    /// `$clog2`, `$bits`, `$signed`, `$unsigned`
    SysCall(String, Vec<Expr>),
    /// `$bits(type)`
    BitsOfType(DataType),
    /// `N'(e)`
    SizeCast(Box<Expr>, Box<Expr>),
    /// `signed'(e)` / `unsigned'(e)`
    SignCast(bool, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillBit {
    Zero,
    One,
    X,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Neg,
    Not,
    LogNot,
    RedAnd,
    RedOr,
    RedXor,
    RedNand,
    RedNor,
    RedXnor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    And,
    Or,
    Xor,
    Xnor,
    LogAnd,
    LogOr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Shl,
    Shr,
    AShl,
    AShr,
}

impl BinaryOp {
    /// Precedence from IEEE 1800-2017 table 11-2: larger binds tighter.
    pub fn precedence(self) -> u8 {
        use BinaryOp::*;
        match self {
            Pow => 12,
            Mul | Div | Mod => 11,
            Add | Sub => 10,
            Shl | Shr | AShl | AShr => 9,
            Lt | Le | Gt | Ge => 8,
            Eq | Ne => 7,
            And => 6,
            Xor | Xnor => 5,
            Or => 4,
            LogAnd => 3,
            LogOr => 2,
        }
    }

    /// `**` is the only right-associative binary operator.
    pub fn right_assoc(self) -> bool {
        self == BinaryOp::Pow
    }
}

/// A number literal, with its 4-state bits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Literal {
    /// `None` for an unsized literal (32 bits or more).
    pub size: Option<u32>,
    pub signed: bool,
    /// Width of `value` and of the masks.
    pub width: u32,
    /// Bit values, least significant first. A bit that is `x` or `z` is 0 here.
    pub value: Vec<bool>,
    /// Bits written as `x`.
    pub x_mask: Vec<bool>,
    /// Bits written as `z` or `?`.
    pub z_mask: Vec<bool>,
    /// The source text, for messages.
    pub text: String,
}

impl Literal {
    pub fn has_xz(&self) -> bool {
        self.x_mask.iter().chain(self.z_mask.iter()).any(|b| *b)
    }
    pub fn has_z(&self) -> bool {
        self.z_mask.iter().any(|b| *b)
    }
}
