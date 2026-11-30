//! The only module that knows about `sv-parser`.
//!
//! [`parse_file`] preprocesses and parses one file, converts the concrete
//! syntax tree into the plain [`crate::ast`] tree, and drops the concrete tree
//! before returning. Pass 3 calls it on every file in parallel, so concrete
//! trees (which are not `Sync`) never cross a thread boundary.
//!
//! Constructs outside the subset are reported here with their FE code and
//! left out of the tree. See `docs/frontend_subset.md`, "Rejected constructs".
//!
//! `sv-parser` does not apply operator precedence: `a + b * c` can come back
//! as `(a + b) * c`. The converter flattens every unparenthesized operator
//! chain back into tokens and re-parses it with the precedence of IEEE
//! 1800-2017 table 11-2.

use crate::ast::*;
use crate::lit::{LiteralError, parse_literal};
use crate::plan::{Diagnostic, FileId, SourceSpan as Span};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use sv_parser as sv;
use sv_parser::{Define, Defines, Locate, RefNode, SyntaxTree, parse_sv_str};

/// Result of parsing one file.
pub struct ParsedFile {
    pub ast: FileAst,
    pub diagnostics: Vec<Diagnostic>,
    /// Macro definitions after the file, for single-compilation-unit mode.
    pub defines: HashMap<String, Option<Define>>,
}

/// Preprocess, parse and convert one file.
pub fn parse_file(
    file_id: FileId,
    text: &str,
    path: &Path,
    defines: &HashMap<String, Option<Define>>,
    incdirs: &[PathBuf],
) -> ParsedFile {
    let defines: Defines = defines.clone();
    match parse_sv_str(text, path, &defines, incdirs, false, false) {
        Ok((tree, defines)) => {
            let mut conv = Converter::new(&tree, file_id, text, path);
            let ast = conv.file();
            ParsedFile {
                ast,
                diagnostics: conv.diags,
                defines: defines.into_iter().collect(),
            }
        }
        Err(err) => {
            let (offset, msg) = match &err {
                sv::Error::Parse(Some((_, off))) => (Some(*off), "syntax error".to_string()),
                sv::Error::Preprocess(Some((_, off))) => {
                    (Some(*off), "preprocessor error".to_string())
                }
                other => (None, format!("{other}")),
            };
            let span = match offset {
                Some(off) => span_at(file_id, text, off, 1),
                None => Span::new(file_id, 0, 1, 1, 0),
            };
            ParsedFile {
                ast: FileAst::default(),
                diagnostics: vec![Diagnostic::error(2, span, msg)],
                defines: defines.into_iter().collect(),
            }
        }
    }
}

/// A span for byte `offset` of `text`.
pub fn span_at(file_id: FileId, text: &str, offset: usize, len: usize) -> Span {
    let offset = offset.min(text.len());
    let before = &text.as_bytes()[..offset];
    let line = before.iter().filter(|b| **b == b'\n').count() as u32 + 1;
    let col = offset
        - before
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |p| p + 1)
        + 1;
    Span::new(file_id, offset as u32, line, col as u32, len as u32)
}

/// Converts one concrete tree into an AST, collecting diagnostics.
struct Converter<'t> {
    tree: &'t SyntaxTree,
    file_id: FileId,
    text: &'t str,
    path: PathBuf,
    diags: Vec<Diagnostic>,
}

/// A token of a flattened operator chain.
enum Tok {
    Operand(Expr),
    Op(BinaryOp),
    /// `? then :` (the `then` part is self-contained between `?` and `:`).
    Question(Expr),
}

impl<'t> Converter<'t> {
    fn new(tree: &'t SyntaxTree, file_id: FileId, text: &'t str, path: &Path) -> Self {
        Self {
            tree,
            file_id,
            text,
            path: path.to_path_buf(),
            diags: Vec::new(),
        }
    }

    // ---------------------------------------------------------------------
    // Locations and text
    // ---------------------------------------------------------------------

    fn span<'a, T: Into<sv::RefNodes<'a>>>(&self, node: T) -> Span {
        let mut first: Option<&Locate> = None;
        let mut last: Option<&Locate> = None;
        for n in sv::Iter::new(node.into()) {
            if let RefNode::Locate(l) = n {
                if first.is_none() {
                    first = Some(l);
                }
                last = Some(l);
            }
        }
        let Some(first) = first else {
            return Span::new(self.file_id, 0, 1, 1, 0);
        };
        let len = last.map_or(first.len, |l| l.offset + l.len - first.offset);
        match self.tree.get_origin(first) {
            Some((p, off)) if p == &self.path || p.as_os_str().is_empty() => {
                span_at(self.file_id, self.text, off, len)
            }
            // Text from an `include`d file or a macro: point at the line in
            // the preprocessed text. A later version can load the include.
            _ => Span::new(self.file_id, first.offset as u32, first.line, 1, len as u32),
        }
    }

    fn text<'a, T: Into<sv::RefNodes<'a>>>(&self, node: T) -> String {
        self.tree
            .get_str_trim(node)
            .unwrap_or("")
            .trim()
            .to_string()
    }

    fn ident<'a, T: Into<sv::RefNodes<'a>>>(&self, node: T) -> String {
        let t = self.text(node);
        // Escaped identifiers: `\foo+bar ` names `foo+bar`.
        t.strip_prefix('\\').unwrap_or(&t).trim().to_string()
    }

    fn err(&mut self, code: u16, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn unsupported<'a, T: Into<sv::RefNodes<'a>>>(&mut self, code: u16, node: T, what: &str) {
        let span = self.span(node);
        let msg = match code {
            100 | 101 | 103 | 109 | 111..=114 | 116 | 117 | 119 | 121 => {
                format!("unsupported SystemVerilog construct: {what}")
            }
            _ => what.to_string(),
        };
        self.err(code, span, msg);
    }

    // ---------------------------------------------------------------------
    // Source text and modules
    // ---------------------------------------------------------------------

    fn file(&mut self) -> FileAst {
        let mut out = FileAst::default();
        let tree = self.tree;
        let Some(RefNode::SourceText(st)) = sv::unwrap_node!(tree, SourceText) else {
            return out;
        };
        for desc in &st.nodes.2 {
            match desc {
                sv::Description::ModuleDeclaration(m) => match m.as_ref() {
                    sv::ModuleDeclaration::Ansi(m) => {
                        if let Some(module) = self.module(m) {
                            out.modules.push(module);
                        }
                    }
                    sv::ModuleDeclaration::Nonansi(m) => {
                        self.unsupported(101, m.as_ref(), "non-ANSI port list")
                    }
                    sv::ModuleDeclaration::Wildcard(m) => {
                        self.unsupported(100, m.as_ref(), "wildcard port list '(.*)'")
                    }
                    other => self.unsupported(100, other, "extern module declaration"),
                },
                sv::Description::ResetallCompilerDirective(_) => {}
                sv::Description::UdpDeclaration(d) => {
                    self.unsupported(119, d.as_ref(), "user-defined primitive")
                }
                sv::Description::InterfaceDeclaration(d) => {
                    self.unsupported(100, d.as_ref(), "interface declaration")
                }
                sv::Description::InterfaceClassDeclaration(d) => {
                    self.unsupported(115, d.as_ref(), "type 'class' is not synthesizable")
                }
                sv::Description::ProgramDeclaration(d) => {
                    self.unsupported(100, d.as_ref(), "program declaration")
                }
                sv::Description::PackageDeclaration(d) => {
                    self.unsupported(114, d.as_ref(), "package declaration")
                }
                sv::Description::PackageItem(d) => {
                    self.unsupported(114, d.as_ref(), "declaration outside a module ($unit)")
                }
                sv::Description::BindDirective(d) => {
                    self.unsupported(100, d.as_ref(), "bind directive")
                }
                sv::Description::ConfigDeclaration(d) => {
                    self.unsupported(100, d.as_ref(), "config declaration")
                }
            }
        }
        out
    }

    fn module(&mut self, m: &sv::ModuleDeclarationAnsi) -> Option<Module> {
        let header = &m.nodes.0;
        let name = self.ident(&header.nodes.3);
        let span = self.span(&header.nodes.3);
        for imp in &header.nodes.4 {
            self.unsupported(114, imp, "package import");
        }
        let mut params = Vec::new();
        if let Some(ppl) = &header.nodes.5 {
            self.param_port_list(ppl, &mut params);
        }
        let mut ports = Vec::new();
        if let Some(lpd) = &header.nodes.6 {
            self.ansi_ports(lpd, &mut ports);
        }
        let has_header_params = !params.is_empty();
        let mut items = Vec::new();
        for item in &m.nodes.2 {
            self.non_port_item(item, has_header_params, &mut items);
        }
        Some(Module {
            name,
            span,
            params,
            ports,
            items,
        })
    }

    fn param_port_list(&mut self, ppl: &sv::ParameterPortList, out: &mut Vec<ParamDecl>) {
        match ppl {
            sv::ParameterPortList::Assignment(a) => {
                // `#(N = 8, parameter M = 2)`: the leading list has no keyword.
                let (list, rest) = &a.nodes.1.nodes.1;
                for pa in list.nodes.0.contents() {
                    self.param_assignment(pa, false, None, out);
                }
                let mut local = false;
                for (_, d) in rest {
                    self.param_port_decl(d, &mut local, out);
                }
            }
            sv::ParameterPortList::Declaration(d) => {
                let mut local = false;
                for decl in d.nodes.1.nodes.1.contents() {
                    self.param_port_decl(decl, &mut local, out);
                }
            }
            sv::ParameterPortList::Empty(_) => {}
        }
    }

    fn param_port_decl(
        &mut self,
        d: &sv::ParameterPortDeclaration,
        local: &mut bool,
        out: &mut Vec<ParamDecl>,
    ) {
        match d {
            sv::ParameterPortDeclaration::ParameterDeclaration(p) => {
                *local = false;
                self.parameter_declaration(p, false, out);
            }
            sv::ParameterPortDeclaration::LocalParameterDeclaration(p) => {
                *local = true;
                self.local_parameter_declaration(p, out);
            }
            sv::ParameterPortDeclaration::ParamList(p) => {
                let ty = self.data_type(&p.nodes.0);
                for pa in p.nodes.1.nodes.0.contents() {
                    self.param_assignment(pa, *local, ty.clone(), out);
                }
            }
            sv::ParameterPortDeclaration::TypeList(t) => {
                self.unsupported(100, t.as_ref(), "type parameter")
            }
        }
    }

    fn parameter_declaration(
        &mut self,
        p: &sv::ParameterDeclaration,
        local: bool,
        out: &mut Vec<ParamDecl>,
    ) {
        match p {
            sv::ParameterDeclaration::Param(p) => {
                let ty = self.data_type_or_implicit(&p.nodes.1);
                for pa in p.nodes.2.nodes.0.contents() {
                    self.param_assignment(pa, local, ty.clone(), out);
                }
            }
            sv::ParameterDeclaration::Type(t) => {
                self.unsupported(100, t.as_ref(), "type parameter")
            }
        }
    }

    fn local_parameter_declaration(
        &mut self,
        p: &sv::LocalParameterDeclaration,
        out: &mut Vec<ParamDecl>,
    ) {
        match p {
            sv::LocalParameterDeclaration::Param(p) => {
                let ty = self.data_type_or_implicit(&p.nodes.1);
                for pa in p.nodes.2.nodes.0.contents() {
                    self.param_assignment(pa, true, ty.clone(), out);
                }
            }
            sv::LocalParameterDeclaration::Type(t) => {
                self.unsupported(100, t.as_ref(), "type parameter")
            }
        }
    }

    fn param_assignment(
        &mut self,
        pa: &sv::ParamAssignment,
        local: bool,
        ty: Option<DataType>,
        out: &mut Vec<ParamDecl>,
    ) {
        let name = self.ident(&pa.nodes.0);
        let span = self.span(&pa.nodes.0);
        if !pa.nodes.1.is_empty() {
            self.unsupported(112, pa, "unpacked parameter");
            return;
        }
        let value = match &pa.nodes.2 {
            None => None,
            Some((_, cpe)) => match cpe {
                sv::ConstantParamExpression::ConstantMintypmaxExpression(m) => match m.as_ref() {
                    sv::ConstantMintypmaxExpression::Unary(e) => self.cexpr(e),
                    other => {
                        self.unsupported(100, other, "min:typ:max expression");
                        None
                    }
                },
                sv::ConstantParamExpression::DataType(dt) => self.data_type_as_expr(dt),
                sv::ConstantParamExpression::Dollar(d) => {
                    self.unsupported(100, d.as_ref(), "'$' parameter value");
                    None
                }
            },
        };
        out.push(ParamDecl {
            name,
            local,
            ty,
            value,
            span,
        });
    }

    /// `#(.W(XLEN))` can parse `XLEN` as a type name. A bare type name with no
    /// dimensions is read back as an identifier expression.
    fn data_type_as_expr(&mut self, dt: &sv::DataType) -> Option<Expr> {
        if let sv::DataType::Type(t) = dt
            && t.nodes.0.is_none()
            && t.nodes.2.is_empty()
        {
            let span = self.span(&t.nodes.1);
            return Some(Expr {
                kind: ExprKind::Ident(self.ident(&t.nodes.1)),
                span,
            });
        }
        self.unsupported(100, dt, "type as a parameter value");
        None
    }

    fn ansi_ports(&mut self, lpd: &sv::ListOfPortDeclarations, out: &mut Vec<PortDecl>) {
        let Some(list) = &lpd.nodes.0.nodes.1 else {
            return;
        };
        let mut prev: Option<(PortDir, DataType)> = None;
        for (_, port) in list.contents() {
            match port {
                sv::AnsiPortDeclaration::Net(p) => {
                    let name = self.ident(&p.nodes.1);
                    let span = self.span(&p.nodes.1);
                    if !p.nodes.2.is_empty() {
                        self.unsupported(112, p.as_ref(), "unpacked port");
                        continue;
                    }
                    if p.nodes.3.is_some() {
                        self.unsupported(100, p.as_ref(), "port default value");
                    }
                    let (dir, ty) = match &p.nodes.0 {
                        None => match &prev {
                            Some(prev) => prev.clone(),
                            None => {
                                self.err(100, span, format!("port '{name}' has no direction"));
                                continue;
                            }
                        },
                        Some(sv::NetPortHeaderOrInterfacePortHeader::NetPortHeader(h)) => {
                            let Some(dir) = self.port_dir(&h.nodes.0, &name, span, &prev) else {
                                continue;
                            };
                            let ty = match &h.nodes.1 {
                                sv::NetPortType::DataType(d) => {
                                    if let Some(nt) = &d.nodes.0 {
                                        self.check_net_type(nt);
                                    }
                                    self.data_type_or_implicit(&d.nodes.1)
                                        .unwrap_or_else(|| DataType::implicit(span))
                                }
                                other => {
                                    self.unsupported(100, other, "net type identifier on a port");
                                    continue;
                                }
                            };
                            (dir, ty)
                        }
                        Some(other) => {
                            self.unsupported(100, other, "interface port");
                            continue;
                        }
                    };
                    prev = Some((dir, ty.clone()));
                    out.push(PortDecl {
                        name,
                        dir,
                        ty,
                        span,
                    });
                }
                sv::AnsiPortDeclaration::Variable(p) => {
                    let name = self.ident(&p.nodes.1);
                    let span = self.span(&p.nodes.1);
                    if !p.nodes.2.is_empty() {
                        self.unsupported(112, p.as_ref(), "unpacked port");
                        continue;
                    }
                    if p.nodes.3.is_some() {
                        self.unsupported(100, p.as_ref(), "port default value");
                    }
                    let (dir, ty) = match &p.nodes.0 {
                        None => match &prev {
                            Some(prev) => prev.clone(),
                            None => {
                                self.err(100, span, format!("port '{name}' has no direction"));
                                continue;
                            }
                        },
                        Some(h) => {
                            let Some(dir) = self.port_dir(&h.nodes.0, &name, span, &prev) else {
                                continue;
                            };
                            let ty = match &h.nodes.1.nodes.0 {
                                sv::VarDataType::DataType(dt) => self.data_type(dt),
                                sv::VarDataType::Var(v) => self.data_type_or_implicit(&v.nodes.1),
                            }
                            .unwrap_or_else(|| DataType::implicit(span));
                            (dir, ty)
                        }
                    };
                    prev = Some((dir, ty.clone()));
                    out.push(PortDecl {
                        name,
                        dir,
                        ty,
                        span,
                    });
                }
                sv::AnsiPortDeclaration::Paren(p) => {
                    self.unsupported(100, p.as_ref(), "port expression '.name(expr)' in a header")
                }
            }
        }
    }

    fn port_dir(
        &mut self,
        dir: &Option<sv::PortDirection>,
        name: &str,
        span: Span,
        prev: &Option<(PortDir, DataType)>,
    ) -> Option<PortDir> {
        match dir {
            Some(sv::PortDirection::Input(_)) => Some(PortDir::Input),
            Some(sv::PortDirection::Output(_)) => Some(PortDir::Output),
            Some(sv::PortDirection::Inout(_)) => {
                self.err(102, span, format!("inout port '{name}' is not supported"));
                None
            }
            Some(sv::PortDirection::Ref(_)) => {
                self.err(100, span, format!("ref port '{name}' is not supported"));
                None
            }
            None => match prev {
                Some((d, _)) => Some(*d),
                None => {
                    self.err(100, span, format!("port '{name}' has no direction"));
                    None
                }
            },
        }
    }

    fn check_net_type(&mut self, nt: &sv::NetType) {
        match nt {
            sv::NetType::Wire(_) | sv::NetType::Uwire(_) => {}
            other => {
                let t = self.text(other);
                self.unsupported(108, other, &format!("net type '{t}' is not supported"));
            }
        }
    }

    // ---------------------------------------------------------------------
    // Types
    // ---------------------------------------------------------------------

    fn data_type_or_implicit(&mut self, d: &sv::DataTypeOrImplicit) -> Option<DataType> {
        match d {
            sv::DataTypeOrImplicit::DataType(dt) => self.data_type(dt),
            sv::DataTypeOrImplicit::ImplicitDataType(i) => {
                if i.nodes.0.is_none() && i.nodes.1.is_empty() {
                    return None;
                }
                let span = self.span(i.as_ref());
                let signing = i
                    .nodes
                    .0
                    .as_ref()
                    .map(|s| matches!(s, sv::Signing::Signed(_)));
                let packed = self.packed_dims(&i.nodes.1);
                Some(DataType {
                    kind: TypeKind::Logic,
                    signing,
                    packed,
                    span,
                })
            }
        }
    }

    fn packed_dims(&mut self, dims: &[sv::PackedDimension]) -> Vec<Range> {
        if dims.len() > 1 {
            self.unsupported(111, &dims[1], "multi-dimensional packed array");
        }
        let mut out = Vec::new();
        for d in dims.iter().take(1) {
            match d {
                sv::PackedDimension::Range(r) => {
                    let cr = &r.nodes.0.nodes.1;
                    if let (Some(msb), Some(lsb)) =
                        (self.cexpr(&cr.nodes.0), self.cexpr(&cr.nodes.2))
                    {
                        out.push(Range { msb, lsb });
                    }
                }
                sv::PackedDimension::UnsizedDimension(u) => self.unsupported(
                    115,
                    u.as_ref(),
                    "unsized dimension '[]' is not synthesizable",
                ),
            }
        }
        out
    }

    fn data_type(&mut self, dt: &sv::DataType) -> Option<DataType> {
        let span = self.span(dt);
        match dt {
            sv::DataType::Vector(v) => {
                let kind = match &v.nodes.0 {
                    sv::IntegerVectorType::Bit(_) => TypeKind::Bit,
                    _ => TypeKind::Logic,
                };
                let signing = v
                    .nodes
                    .1
                    .as_ref()
                    .map(|s| matches!(s, sv::Signing::Signed(_)));
                let packed = self.packed_dims(&v.nodes.2);
                Some(DataType {
                    kind,
                    signing,
                    packed,
                    span,
                })
            }
            sv::DataType::Atom(a) => {
                let kind = match &a.nodes.0 {
                    sv::IntegerAtomType::Int(_) => TypeKind::Int,
                    sv::IntegerAtomType::Integer(_) => TypeKind::Integer,
                    other => {
                        let t = self.text(other);
                        self.unsupported(100, other, &format!("type '{t}'"));
                        return None;
                    }
                };
                let signing = a
                    .nodes
                    .1
                    .as_ref()
                    .map(|s| matches!(s, sv::Signing::Signed(_)));
                Some(DataType {
                    kind,
                    signing,
                    packed: Vec::new(),
                    span,
                })
            }
            sv::DataType::Enum(e) => {
                let base = match &e.nodes.1 {
                    None => None,
                    Some(sv::EnumBaseType::Atom(a)) => {
                        let kind = match &a.nodes.0 {
                            sv::IntegerAtomType::Int(_) => TypeKind::Int,
                            sv::IntegerAtomType::Integer(_) => TypeKind::Integer,
                            other => {
                                let t = self.text(other);
                                self.unsupported(100, other, &format!("type '{t}'"));
                                return None;
                            }
                        };
                        Some(DataType {
                            kind,
                            signing: a
                                .nodes
                                .1
                                .as_ref()
                                .map(|s| matches!(s, sv::Signing::Signed(_))),
                            packed: Vec::new(),
                            span,
                        })
                    }
                    Some(sv::EnumBaseType::Vector(v)) => {
                        let kind = match &v.nodes.0 {
                            sv::IntegerVectorType::Bit(_) => TypeKind::Bit,
                            _ => TypeKind::Logic,
                        };
                        let packed = match &v.nodes.2 {
                            Some(d) => self.packed_dims(std::slice::from_ref(d)),
                            None => Vec::new(),
                        };
                        Some(DataType {
                            kind,
                            signing: v
                                .nodes
                                .1
                                .as_ref()
                                .map(|s| matches!(s, sv::Signing::Signed(_))),
                            packed,
                            span,
                        })
                    }
                    Some(sv::EnumBaseType::Type(t)) => {
                        if t.nodes.1.is_some() {
                            self.unsupported(111, t.as_ref(), "dimensions on an enum base type");
                        }
                        Some(DataType {
                            kind: TypeKind::Named(self.ident(&t.nodes.0)),
                            signing: None,
                            packed: Vec::new(),
                            span,
                        })
                    }
                };
                let mut labels = Vec::new();
                for decl in e.nodes.2.nodes.1.contents() {
                    let name = self.ident(&decl.nodes.0);
                    let lspan = self.span(&decl.nodes.0);
                    if decl.nodes.1.is_some() {
                        self.unsupported(100, decl, "enum label range");
                    }
                    let value = match &decl.nodes.2 {
                        Some((_, ce)) => self.cexpr(ce),
                        None => None,
                    };
                    labels.push((name, value, lspan));
                }
                if !e.nodes.3.is_empty() {
                    self.unsupported(111, &e.nodes.3[0], "packed dimensions on an enum");
                }
                Some(DataType {
                    kind: TypeKind::Enum(Box::new(EnumType { base, labels })),
                    signing: None,
                    packed: Vec::new(),
                    span,
                })
            }
            sv::DataType::Type(t) => {
                if t.nodes.0.is_some() {
                    self.unsupported(114, t.as_ref(), "package-scoped type");
                    return None;
                }
                let packed = self.packed_dims(&t.nodes.2);
                if !packed.is_empty() {
                    self.unsupported(111, t.as_ref(), "packed dimensions on a named type");
                    return None;
                }
                Some(DataType {
                    kind: TypeKind::Named(self.ident(&t.nodes.1)),
                    signing: None,
                    packed: Vec::new(),
                    span,
                })
            }
            sv::DataType::StructUnion(s) => {
                self.unsupported(111, s.as_ref(), "struct or union type");
                None
            }
            sv::DataType::NonIntegerType(n) => {
                let t = self.text(n.as_ref());
                self.unsupported(115, n.as_ref(), &format!("type '{t}' is not synthesizable"));
                None
            }
            other => {
                let t = self.text(other);
                let first = t.split_whitespace().next().unwrap_or("").to_string();
                self.unsupported(115, other, &format!("type '{first}' is not synthesizable"));
                None
            }
        }
    }

    // ---------------------------------------------------------------------
    // Module items
    // ---------------------------------------------------------------------

    fn non_port_item(&mut self, item: &sv::NonPortModuleItem, hp: bool, out: &mut Vec<Item>) {
        match item {
            sv::NonPortModuleItem::GenerateRegion(g) => {
                for gi in &g.nodes.1 {
                    self.generate_item(gi, hp, out);
                }
            }
            sv::NonPortModuleItem::ModuleOrGenerateItem(m) => self.mog_item(m, hp, out),
            sv::NonPortModuleItem::SpecifyBlock(s) => {
                self.unsupported(119, s.as_ref(), "specify block")
            }
            sv::NonPortModuleItem::Specparam(s) => {
                self.unsupported(119, s.as_ref(), "specparam declaration")
            }
            sv::NonPortModuleItem::TimeunitsDeclaration(_) => {}
            other => self.unsupported(100, other, "nested design unit declaration"),
        }
    }

    fn generate_item(&mut self, gi: &sv::GenerateItem, hp: bool, out: &mut Vec<Item>) {
        match gi {
            sv::GenerateItem::ModuleOrGenerateItem(m) => self.mog_item(m, hp, out),
            other => self.unsupported(100, other, "interface or checker generate item"),
        }
    }

    fn generate_block(&mut self, b: &sv::GenerateBlock, hp: bool) -> GenBlock {
        let span = self.span(b);
        match b {
            sv::GenerateBlock::GenerateItem(gi) => {
                let mut items = Vec::new();
                self.generate_item(gi, hp, &mut items);
                GenBlock {
                    label: None,
                    items,
                    span,
                }
            }
            sv::GenerateBlock::Multiple(m) => {
                let label = m
                    .nodes
                    .0
                    .as_ref()
                    .map(|(id, _)| self.ident(id))
                    .or_else(|| m.nodes.2.as_ref().map(|(_, id)| self.ident(id)));
                let mut items = Vec::new();
                for gi in &m.nodes.3 {
                    self.generate_item(gi, hp, &mut items);
                }
                GenBlock { label, items, span }
            }
        }
    }

    fn mog_item(&mut self, m: &sv::ModuleOrGenerateItem, hp: bool, out: &mut Vec<Item>) {
        match m {
            sv::ModuleOrGenerateItem::Parameter(p) => self.unsupported(100, p.as_ref(), "defparam"),
            sv::ModuleOrGenerateItem::Gate(g) => {
                self.unsupported(119, g.as_ref(), "gate primitive")
            }
            sv::ModuleOrGenerateItem::Udp(u) => {
                self.unsupported(119, u.as_ref(), "user-defined primitive instance")
            }
            sv::ModuleOrGenerateItem::Module(mi) => self.module_instantiation(&mi.nodes.1, out),
            sv::ModuleOrGenerateItem::ModuleItem(mi) => self.common_item(&mi.nodes.1, hp, out),
        }
    }

    fn common_item(&mut self, c: &sv::ModuleCommonItem, hp: bool, out: &mut Vec<Item>) {
        match c {
            sv::ModuleCommonItem::ModuleOrGenerateItemDeclaration(d) => match d.as_ref() {
                sv::ModuleOrGenerateItemDeclaration::PackageOrGenerateItemDeclaration(p) => {
                    self.package_or_generate_decl(p, hp, out)
                }
                sv::ModuleOrGenerateItemDeclaration::GenvarDeclaration(_) => {}
                other => self.unsupported(100, other, "clocking or disable declaration"),
            },
            sv::ModuleCommonItem::ContinuousAssign(a) => self.continuous_assign(a, out),
            sv::ModuleCommonItem::AlwaysConstruct(a) => {
                if let Some(a) = self.always(a) {
                    out.push(Item::Always(a));
                }
            }
            sv::ModuleCommonItem::LoopGenerateConstruct(l) => {
                if let Some(g) = self.loop_generate(l, hp) {
                    out.push(Item::GenFor(g));
                }
            }
            sv::ModuleCommonItem::ConditionalGenerateConstruct(c) => match c.as_ref() {
                sv::ConditionalGenerateConstruct::If(i) => {
                    let span = self.span(i.as_ref());
                    let Some(cond) = self.cexpr(&i.nodes.1.nodes.1) else {
                        return;
                    };
                    let then = self.generate_block(&i.nodes.2, hp);
                    let otherwise = i.nodes.3.as_ref().map(|(_, b)| self.generate_block(b, hp));
                    out.push(Item::GenIf(GenIf {
                        arms: vec![(cond, then)],
                        otherwise,
                        span,
                    }));
                }
                sv::ConditionalGenerateConstruct::Case(c) => {
                    let span = self.span(c.as_ref());
                    let Some(expr) = self.cexpr(&c.nodes.1.nodes.1) else {
                        return;
                    };
                    let mut arms = Vec::new();
                    let mut default = None;
                    for item in &c.nodes.2 {
                        match item {
                            sv::CaseGenerateItem::Nondefault(n) => {
                                let labels = n
                                    .nodes
                                    .0
                                    .contents()
                                    .into_iter()
                                    .filter_map(|e| self.cexpr(e))
                                    .collect();
                                arms.push((labels, self.generate_block(&n.nodes.2, hp)));
                            }
                            sv::CaseGenerateItem::Default(d) => {
                                default = Some(self.generate_block(&d.nodes.2, hp))
                            }
                        }
                    }
                    out.push(Item::GenCase(GenCase {
                        expr,
                        arms,
                        default,
                        span,
                    }));
                }
            },
            sv::ModuleCommonItem::InitialConstruct(i) => {
                self.unsupported(120, i.as_ref(), "'initial' block is not supported")
            }
            sv::ModuleCommonItem::FinalConstruct(f) => {
                self.unsupported(120, f.as_ref(), "'final' block is not supported")
            }
            sv::ModuleCommonItem::AssertionItem(a) => {
                self.unsupported(117, a.as_ref(), "concurrent assertion")
            }
            sv::ModuleCommonItem::ElaborationSystemTask(e) => {
                let t = self.text(e.as_ref());
                let name = t.split(['(', ';', ' ']).next().unwrap_or("").to_string();
                self.unsupported(
                    118,
                    e.as_ref(),
                    &format!("system task '{name}' is not supported"),
                );
            }
            sv::ModuleCommonItem::InterfaceInstantiation(i) => {
                self.unsupported(100, i.as_ref(), "interface instantiation")
            }
            sv::ModuleCommonItem::ProgramInstantiation(p) => {
                self.unsupported(100, p.as_ref(), "program instantiation")
            }
            sv::ModuleCommonItem::BindDirective(b) => {
                self.unsupported(100, b.as_ref(), "bind directive")
            }
            sv::ModuleCommonItem::NetAlias(n) => self.unsupported(100, n.as_ref(), "net alias"),
        }
    }

    fn package_or_generate_decl(
        &mut self,
        p: &sv::PackageOrGenerateItemDeclaration,
        hp: bool,
        out: &mut Vec<Item>,
    ) {
        use sv::PackageOrGenerateItemDeclaration as P;
        match p {
            P::NetDeclaration(n) => self.net_declaration(n, out),
            P::DataDeclaration(d) => self.data_declaration(d, out),
            P::TaskDeclaration(t) => self.unsupported(109, t.as_ref(), "task declaration"),
            P::FunctionDeclaration(f) => self.unsupported(109, f.as_ref(), "function declaration"),
            P::LocalParameterDeclaration(l) => {
                let mut params = Vec::new();
                self.local_parameter_declaration(&l.0, &mut params);
                out.extend(params.into_iter().map(Item::Param));
            }
            P::ParameterDeclaration(pd) => {
                // A body `parameter` is a `localparam` when the header has a
                // parameter list (IEEE 1800-2017 §6.20.1).
                let mut params = Vec::new();
                self.parameter_declaration(&pd.0, hp, &mut params);
                out.extend(params.into_iter().map(Item::Param));
            }
            P::CovergroupDeclaration(c) => {
                self.unsupported(117, c.as_ref(), "covergroup declaration")
            }
            P::AssertionItemDeclaration(a) => {
                self.unsupported(117, a.as_ref(), "property or sequence declaration")
            }
            P::CheckerDeclaration(c) => self.unsupported(117, c.as_ref(), "checker declaration"),
            P::ClassDeclaration(c) => {
                self.unsupported(115, c.as_ref(), "type 'class' is not synthesizable")
            }
            P::Empty(_) => {}
            other => self.unsupported(100, other, "declaration"),
        }
    }

    fn net_declaration(&mut self, n: &sv::NetDeclaration, out: &mut Vec<Item>) {
        match n {
            sv::NetDeclaration::NetType(n) => {
                self.check_net_type(&n.nodes.0);
                if n.nodes.1.is_some() {
                    self.unsupported(100, n.as_ref(), "drive or charge strength");
                }
                if let Some(d) = &n.nodes.4 {
                    let t = self.text(d);
                    self.unsupported(106, d, &format!("delay '{t}' is not supported"));
                }
                let span0 = self.span(n.as_ref());
                let ty = self
                    .data_type_or_implicit(&n.nodes.3)
                    .unwrap_or_else(|| DataType::implicit(span0));
                for nda in n.nodes.5.nodes.0.contents() {
                    let name = self.ident(&nda.nodes.0);
                    let span = self.span(&nda.nodes.0);
                    let unpacked = self.unpacked_dims(&nda.nodes.1);
                    let init = nda.nodes.2.as_ref().and_then(|(_, e)| self.expr(e));
                    out.push(Item::Var(VarDecl {
                        name,
                        ty: ty.clone(),
                        unpacked,
                        init,
                        net: true,
                        span,
                    }));
                }
            }
            // `state_t state;` parses as a net of a user-defined nettype. A
            // nettype is not in the subset, so read it as a variable of the
            // named (typedef) type.
            sv::NetDeclaration::NetTypeIdentifier(n) => {
                if let Some(d) = &n.nodes.1 {
                    let t = self.text(d);
                    self.unsupported(106, d, &format!("delay '{t}' is not supported"));
                }
                let tspan = self.span(&n.nodes.0);
                let ty = DataType {
                    kind: TypeKind::Named(self.ident(&n.nodes.0)),
                    signing: None,
                    packed: Vec::new(),
                    span: tspan,
                };
                for nda in n.nodes.2.nodes.0.contents() {
                    let name = self.ident(&nda.nodes.0);
                    let span = self.span(&nda.nodes.0);
                    let unpacked = self.unpacked_dims(&nda.nodes.1);
                    let init = nda.nodes.2.as_ref().and_then(|(_, e)| self.expr(e));
                    out.push(Item::Var(VarDecl {
                        name,
                        ty: ty.clone(),
                        unpacked,
                        init,
                        net: false,
                        span,
                    }));
                }
            }
            other => self.unsupported(100, other, "interconnect declaration"),
        }
    }

    fn unpacked_dims(&mut self, dims: &[sv::UnpackedDimension]) -> Option<Unpacked> {
        if dims.len() > 1 {
            self.unsupported(112, &dims[1], "multi-dimensional unpacked array");
        }
        dims.first().and_then(|d| self.unpacked_dim(d))
    }

    fn unpacked_dim(&mut self, d: &sv::UnpackedDimension) -> Option<Unpacked> {
        match d {
            sv::UnpackedDimension::Range(r) => {
                let cr = &r.nodes.0.nodes.1;
                let msb = self.cexpr(&cr.nodes.0)?;
                let lsb = self.cexpr(&cr.nodes.2)?;
                Some(Unpacked::Range(Range { msb, lsb }))
            }
            sv::UnpackedDimension::Expression(e) => {
                Some(Unpacked::Size(self.cexpr(&e.nodes.0.nodes.1)?))
            }
        }
    }

    fn data_declaration(&mut self, d: &sv::DataDeclaration, out: &mut Vec<Item>) {
        match d {
            sv::DataDeclaration::Variable(v) => {
                if v.nodes.0.is_some() {
                    self.unsupported(100, v.as_ref(), "const variable");
                }
                let span0 = self.span(v.as_ref());
                let ty = self
                    .data_type_or_implicit(&v.nodes.3)
                    .unwrap_or_else(|| DataType::implicit(span0));
                for vda in v.nodes.4.nodes.0.contents() {
                    match vda {
                        sv::VariableDeclAssignment::Variable(var) => {
                            let name = self.ident(&var.nodes.0);
                            let span = self.span(&var.nodes.0);
                            let mut unpacked = None;
                            if var.nodes.1.len() > 1 {
                                self.unsupported(
                                    112,
                                    &var.nodes.1[1],
                                    "multi-dimensional unpacked array",
                                );
                            }
                            if let Some(dim) = var.nodes.1.first() {
                                match dim {
                                    sv::VariableDimension::UnpackedDimension(u) => {
                                        unpacked = self.unpacked_dim(u)
                                    }
                                    other => self.unsupported(
                                        115,
                                        other,
                                        "dynamic, associative or queue array is not synthesizable",
                                    ),
                                }
                            }
                            let init = var.nodes.2.as_ref().and_then(|(_, e)| self.expr(e));
                            out.push(Item::Var(VarDecl {
                                name,
                                ty: ty.clone(),
                                unpacked,
                                init,
                                net: false,
                                span,
                            }));
                        }
                        other => self.unsupported(
                            115,
                            other,
                            "dynamic array or class variable is not synthesizable",
                        ),
                    }
                }
            }
            sv::DataDeclaration::TypeDeclaration(t) => match t.as_ref() {
                sv::TypeDeclaration::DataType(td) => {
                    let name = self.ident(&td.nodes.2);
                    let span = self.span(&td.nodes.2);
                    if !td.nodes.3.is_empty() {
                        self.unsupported(112, &td.nodes.3[0], "unpacked typedef");
                    }
                    if let Some(ty) = self.data_type(&td.nodes.1) {
                        out.push(Item::Typedef(Typedef { name, ty, span }));
                    }
                }
                other => self.unsupported(100, other, "forward or interface typedef"),
            },
            sv::DataDeclaration::PackageImportDeclaration(p) => {
                self.unsupported(114, p.as_ref(), "package import")
            }
            sv::DataDeclaration::NetTypeDeclaration(n) => {
                self.unsupported(100, n.as_ref(), "nettype declaration")
            }
        }
    }

    fn continuous_assign(&mut self, a: &sv::ContinuousAssign, out: &mut Vec<Item>) {
        match a {
            sv::ContinuousAssign::Net(n) => {
                if n.nodes.1.is_some() {
                    self.unsupported(100, n.as_ref(), "drive strength");
                }
                if let Some(d) = &n.nodes.2 {
                    let t = self.text(d);
                    self.unsupported(106, d, &format!("delay '{t}' is not supported"));
                    return;
                }
                for na in n.nodes.3.nodes.0.contents() {
                    let span = self.span(na);
                    let lhs = self.net_lvalue(&na.nodes.0);
                    let rhs = self.expr(&na.nodes.2);
                    if let (Some(lhs), Some(rhs)) = (lhs, rhs) {
                        out.push(Item::Assign(ContAssign { lhs, rhs, span }));
                    }
                }
            }
            sv::ContinuousAssign::Variable(v) => {
                if let Some(d) = &v.nodes.1 {
                    let t = self.text(d);
                    self.unsupported(106, d, &format!("delay '{t}' is not supported"));
                    return;
                }
                for va in v.nodes.2.nodes.0.contents() {
                    let span = self.span(va);
                    let lhs = self.var_lvalue(&va.nodes.0);
                    let rhs = self.expr(&va.nodes.2);
                    if let (Some(lhs), Some(rhs)) = (lhs, rhs) {
                        out.push(Item::Assign(ContAssign { lhs, rhs, span }));
                    }
                }
            }
        }
    }

    fn loop_generate(&mut self, l: &sv::LoopGenerateConstruct, hp: bool) -> Option<GenFor> {
        let span = self.span(l);
        let (init, _, cond, _, iter) = &l.nodes.1.nodes.1;
        let genvar = self.ident(&init.nodes.1);
        let init_e = self.cexpr(&init.nodes.3)?;
        let cond_e = self.cexpr(&cond.nodes.0)?;
        let step = match iter {
            sv::GenvarIteration::Assignment(a) => {
                let op = self.text(&a.nodes.1);
                let op = op.trim_end_matches('=').to_string();
                GenStep::Assign(op, self.cexpr(&a.nodes.2.nodes.0)?)
            }
            sv::GenvarIteration::Prefix(p) => {
                if self.text(&p.nodes.0) == "++" {
                    GenStep::Inc
                } else {
                    GenStep::Dec
                }
            }
            sv::GenvarIteration::Suffix(s) => {
                if self.text(&s.nodes.1) == "++" {
                    GenStep::Inc
                } else {
                    GenStep::Dec
                }
            }
        };
        let body = self.generate_block(&l.nodes.2, hp);
        Some(GenFor {
            genvar,
            init: init_e,
            cond: cond_e,
            step,
            body,
            span,
        })
    }

    fn module_instantiation(&mut self, mi: &sv::ModuleInstantiation, out: &mut Vec<Item>) {
        let module = self.ident(&mi.nodes.0);
        let params = match &mi.nodes.1 {
            None => ParamOverrides::None,
            Some(pva) => match &pva.nodes.1.nodes.1 {
                None => ParamOverrides::None,
                Some(sv::ListOfParameterAssignments::Ordered(o)) => {
                    let mut v = Vec::new();
                    for opa in o.nodes.0.contents() {
                        if let Some(e) = self.param_expression(&opa.nodes.0) {
                            v.push(e);
                        }
                    }
                    ParamOverrides::Ordered(v)
                }
                Some(sv::ListOfParameterAssignments::Named(n)) => {
                    let mut v = Vec::new();
                    for npa in n.nodes.0.contents() {
                        let name = self.ident(&npa.nodes.1);
                        let span = self.span(&npa.nodes.1);
                        let e = npa
                            .nodes
                            .2
                            .nodes
                            .1
                            .as_ref()
                            .and_then(|pe| self.param_expression(pe));
                        v.push((name, e, span));
                    }
                    ParamOverrides::Named(v)
                }
            },
        };
        for hi in mi.nodes.2.contents() {
            let name = self.ident(&hi.nodes.0.nodes.0);
            let span = self.span(&hi.nodes.0.nodes.0);
            if !hi.nodes.0.nodes.1.is_empty() {
                self.unsupported(100, &hi.nodes.0, "array of instances");
                continue;
            }
            let conns = match &hi.nodes.1.nodes.1 {
                None => PortConns::Ordered(Vec::new()),
                Some(sv::ListOfPortConnections::Ordered(o)) => {
                    let mut v = Vec::new();
                    for opc in o.nodes.0.contents() {
                        let cspan = self.span(opc);
                        let e = opc.nodes.1.as_ref().and_then(|e| self.expr(e));
                        v.push((e, cspan));
                    }
                    // `u()` parses as one empty ordered connection.
                    if v.len() == 1 && v[0].0.is_none() {
                        v.clear();
                    }
                    PortConns::Ordered(v)
                }
                Some(sv::ListOfPortConnections::Named(n)) => {
                    let mut v = Vec::new();
                    for npc in n.nodes.0.contents() {
                        match npc {
                            sv::NamedPortConnection::Identifier(id) => {
                                let port = self.ident(&id.nodes.2);
                                let cspan = self.span(&id.nodes.2);
                                let expr = match &id.nodes.3 {
                                    None => ConnExpr::Implicit,
                                    Some(p) => match &p.nodes.1 {
                                        None => ConnExpr::Empty,
                                        Some(e) => match self.expr(e) {
                                            Some(e) => ConnExpr::Expr(e),
                                            None => continue,
                                        },
                                    },
                                };
                                v.push(NamedConn {
                                    port,
                                    expr,
                                    span: cspan,
                                });
                            }
                            sv::NamedPortConnection::Asterisk(a) => {
                                self.unsupported(103, a.as_ref(), "wildcard port connection '.*'")
                            }
                        }
                    }
                    PortConns::Named(v)
                }
            };
            out.push(Item::Instance(Instance {
                module: module.clone(),
                name,
                params: params.clone(),
                conns,
                span,
            }));
        }
    }

    fn param_expression(&mut self, pe: &sv::ParamExpression) -> Option<Expr> {
        match pe {
            sv::ParamExpression::MintypmaxExpression(m) => match m.as_ref() {
                sv::MintypmaxExpression::Expression(e) => self.expr(e),
                other => {
                    self.unsupported(100, other, "min:typ:max expression");
                    None
                }
            },
            sv::ParamExpression::DataType(dt) => self.data_type_as_expr(dt),
            sv::ParamExpression::Dollar(d) => {
                self.unsupported(100, d.as_ref(), "'$' parameter value");
                None
            }
        }
    }

    // ---------------------------------------------------------------------
    // Processes and statements
    // ---------------------------------------------------------------------

    fn always(&mut self, a: &sv::AlwaysConstruct) -> Option<Always> {
        let span = self.span(&a.nodes.0);
        let stmt = &a.nodes.1;
        match &a.nodes.0 {
            sv::AlwaysKeyword::AlwaysComb(_) => {
                if let sv::StatementItem::ProceduralTimingControlStatement(t) = &stmt.nodes.2 {
                    self.unsupported(
                        106,
                        t.as_ref(),
                        "timing control inside 'always_comb' is not supported",
                    );
                    return None;
                }
                let body = self.statement(stmt)?;
                Some(Always {
                    kind: AlwaysKind::Comb,
                    events: Vec::new(),
                    body,
                    span,
                })
            }
            sv::AlwaysKeyword::AlwaysLatch(k) => {
                self.unsupported(
                    104,
                    k.as_ref(),
                    "'always_latch' infers a latch, which is not supported",
                );
                None
            }
            sv::AlwaysKeyword::AlwaysFf(_) | sv::AlwaysKeyword::Always(_) => {
                let is_ff = matches!(&a.nodes.0, sv::AlwaysKeyword::AlwaysFf(_));
                let sv::StatementItem::ProceduralTimingControlStatement(t) = &stmt.nodes.2 else {
                    self.err(
                        if is_ff { 105 } else { 106 },
                        span,
                        "'always' without an event control is not supported",
                    );
                    return None;
                };
                let body_node = &t.nodes.1;
                match &t.nodes.0 {
                    sv::ProceduralTimingControl::EventControl(ec) => match ec.as_ref() {
                        sv::EventControl::Asterisk(_) | sv::EventControl::ParenAsterisk(_) => {
                            if is_ff {
                                self.err(
                                    105,
                                    span,
                                    "event control must be one clock edge, optionally with one reset edge",
                                );
                                return None;
                            }
                            let body = self.statement_or_null(body_node)?;
                            Some(Always {
                                kind: AlwaysKind::Comb,
                                events: Vec::new(),
                                body,
                                span,
                            })
                        }
                        sv::EventControl::EventExpression(ee) => {
                            let mut events = Vec::new();
                            let mut levels = Vec::new();
                            self.event_expression(&ee.nodes.1.nodes.1, &mut events, &mut levels)?;
                            if !levels.is_empty() && !events.is_empty() {
                                self.err(
                                    105,
                                    span,
                                    "event control must be one clock edge, optionally with one reset edge",
                                );
                                return None;
                            }
                            if !levels.is_empty() {
                                // `always @(a or b)`: a level-sensitive list.
                                // v1 accepts only `always @*` for combinational
                                // logic, because an incomplete list means
                                // something different in simulation and
                                // synthesis.
                                let body = self.statement_or_null(body_node)?;
                                let _ = body;
                                self.err(
                                    104,
                                    span,
                                    format!(
                                        "level-sensitive event list @({}): use 'always_comb' or 'always @*'",
                                        levels.join(" or ")
                                    ),
                                );
                                return None;
                            }
                            if events.len() > 2 {
                                self.err(
                                    105,
                                    span,
                                    "event control must be one clock edge, optionally with one reset edge",
                                );
                                return None;
                            }
                            let body = self.statement_or_null(body_node)?;
                            Some(Always {
                                kind: AlwaysKind::Ff,
                                events,
                                body,
                                span,
                            })
                        }
                        other => {
                            self.unsupported(
                                115,
                                other,
                                "named event control is not synthesizable",
                            );
                            None
                        }
                    },
                    other => {
                        let t = self.text(other);
                        self.unsupported(106, other, &format!("delay '{t}' is not supported"));
                        None
                    }
                }
            }
        }
    }

    fn event_expression(
        &mut self,
        e: &sv::EventExpression,
        events: &mut Vec<EdgeEvent>,
        levels: &mut Vec<String>,
    ) -> Option<()> {
        match e {
            sv::EventExpression::Expression(x) => {
                if x.nodes.2.is_some() {
                    self.unsupported(100, x.as_ref(), "'iff' in an event control");
                    return None;
                }
                let span = self.span(&x.nodes.1);
                let signal = self.text(&x.nodes.1);
                let simple = signal
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
                match &x.nodes.0 {
                    None => levels.push(signal),
                    Some(edge) => {
                        let edge = match edge {
                            sv::EdgeIdentifier::Posedge(_) => Edge::Pos,
                            sv::EdgeIdentifier::Negedge(_) => Edge::Neg,
                            sv::EdgeIdentifier::Edge(_) => {
                                self.err(
                                    105,
                                    span,
                                    "event control must be one clock edge, optionally with one reset edge",
                                );
                                return None;
                            }
                        };
                        if !simple {
                            self.err(
                                105,
                                span,
                                format!("edge event on '{signal}' must name a signal"),
                            );
                            return None;
                        }
                        events.push(EdgeEvent { edge, signal, span });
                    }
                }
                Some(())
            }
            sv::EventExpression::Or(o) => {
                self.event_expression(&o.nodes.0, events, levels)?;
                self.event_expression(&o.nodes.2, events, levels)
            }
            sv::EventExpression::Comma(c) => {
                self.event_expression(&c.nodes.0, events, levels)?;
                self.event_expression(&c.nodes.2, events, levels)
            }
            sv::EventExpression::Paren(p) => {
                self.event_expression(&p.nodes.0.nodes.1, events, levels)
            }
            sv::EventExpression::Sequence(s) => {
                self.unsupported(117, s.as_ref(), "sequence event");
                None
            }
        }
    }

    fn statement_or_null(&mut self, s: &sv::StatementOrNull) -> Option<Stmt> {
        match s {
            sv::StatementOrNull::Statement(st) => self.statement(st),
            sv::StatementOrNull::Attribute(_) => Some(Stmt::Null),
        }
    }

    fn statement(&mut self, s: &sv::Statement) -> Option<Stmt> {
        use sv::StatementItem as S;
        let span = self.span(s);
        match &s.nodes.2 {
            S::BlockingAssignment(b) => match &b.0 {
                sv::BlockingAssignment::OperatorAssignment(oa) => {
                    let op = self.text(&oa.nodes.1);
                    if op != "=" {
                        self.unsupported(116, oa.as_ref(), &format!("assignment operator '{op}'"));
                        return None;
                    }
                    let lhs = self.var_lvalue(&oa.nodes.0)?;
                    let rhs = self.expr(&oa.nodes.2)?;
                    Some(Stmt::Blocking { lhs, rhs, span })
                }
                sv::BlockingAssignment::Variable(v) => {
                    let t = self.text(&v.nodes.2);
                    self.unsupported(106, v.as_ref(), &format!("delay '{t}' is not supported"));
                    None
                }
                other => {
                    self.unsupported(115, other, "'new' is not synthesizable");
                    None
                }
            },
            S::NonblockingAssignment(n) => {
                let n = &n.0;
                if let Some(d) = &n.nodes.2 {
                    let t = self.text(d);
                    self.unsupported(106, d, &format!("delay '{t}' is not supported"));
                    return None;
                }
                let lhs = self.var_lvalue(&n.nodes.0)?;
                let rhs = self.expr(&n.nodes.3)?;
                Some(Stmt::Nonblocking { lhs, rhs, span })
            }
            S::ProceduralContinuousAssignment(p) => {
                let kw = self
                    .text(&p.0)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string();
                self.unsupported(121, &p.0, &format!("procedural '{kw}'"));
                None
            }
            S::CaseStatement(c) => self.case_statement(c, span),
            S::ConditionalStatement(c) => self.conditional(c, span),
            S::IncOrDecExpression(i) => {
                self.unsupported(116, &i.0, "'++' / '--'");
                None
            }
            S::SubroutineCallStatement(sc) => {
                let t = self.text(sc.as_ref());
                if t.starts_with('$') {
                    let name = t.split(['(', ';', ' ']).next().unwrap_or("").to_string();
                    self.unsupported(
                        118,
                        sc.as_ref(),
                        &format!("system task '{name}' is not supported"),
                    );
                } else {
                    self.unsupported(109, sc.as_ref(), "task call");
                }
                None
            }
            S::LoopStatement(l) => {
                self.unsupported(113, l.as_ref(), "procedural loop");
                None
            }
            S::ProceduralTimingControlStatement(t) => {
                let tt = self.text(&t.nodes.0);
                if tt.starts_with('#') {
                    self.unsupported(106, &t.nodes.0, &format!("delay '{tt}' is not supported"));
                } else {
                    self.unsupported(
                        106,
                        &t.nodes.0,
                        "event control inside a process is not supported",
                    );
                }
                None
            }
            S::WaitStatement(w) => {
                self.unsupported(106, w.as_ref(), "'wait' is not supported");
                None
            }
            S::ParBlock(p) => {
                self.unsupported(106, p.as_ref(), "'fork' is not supported");
                None
            }
            S::SeqBlock(b) => {
                let mut decls = Vec::new();
                for bid in &b.nodes.2 {
                    match bid {
                        sv::BlockItemDeclaration::Data(d) => {
                            let mut items = Vec::new();
                            self.data_declaration(&d.nodes.1, &mut items);
                            for it in items {
                                match it {
                                    Item::Var(v) => {
                                        if v.unpacked.is_some() {
                                            self.err(112, v.span, "unpacked array in a procedural block");
                                        } else {
                                            decls.push(v);
                                        }
                                    }
                                    Item::Typedef(t) => {
                                        self.err(100, t.span, "unsupported SystemVerilog construct: typedef in a procedural block")
                                    }
                                    _ => {}
                                }
                            }
                        }
                        other => {
                            self.unsupported(100, other, "parameter or let in a procedural block")
                        }
                    }
                }
                let mut stmts = Vec::new();
                for st in &b.nodes.3 {
                    if let Some(st) = self.statement_or_null(st) {
                        stmts.push(st);
                    }
                }
                Some(Stmt::Block { decls, stmts, span })
            }
            S::ProceduralAssertionStatement(a) => {
                self.unsupported(117, a.as_ref(), "immediate or procedural assertion");
                None
            }
            S::ExpectPropertyStatement(e) => {
                self.unsupported(117, e.as_ref(), "expect statement");
                None
            }
            S::DisableStatement(d) => {
                self.unsupported(100, d.as_ref(), "disable statement");
                None
            }
            S::EventTrigger(e) => {
                self.unsupported(115, e.as_ref(), "event trigger is not synthesizable");
                None
            }
            S::JumpStatement(j) => {
                self.unsupported(100, j.as_ref(), "jump statement");
                None
            }
            other => {
                self.unsupported(100, other, "statement");
                None
            }
        }
    }

    fn conditional(&mut self, c: &sv::ConditionalStatement, span: Span) -> Option<Stmt> {
        // `if (a) .. else if (b) .. else ..` becomes nested `If`s.
        let cond = self.cond_predicate(&c.nodes.2.nodes.1)?;
        let then = self.statement_or_null(&c.nodes.3)?;
        let mut tail: Option<Box<Stmt>> = match &c.nodes.5 {
            Some((_, s)) => Some(Box::new(self.statement_or_null(s)?)),
            None => None,
        };
        for (_, _, pred, body) in c.nodes.4.iter().rev() {
            let espan = self.span(pred);
            let cond = self.cond_predicate(&pred.nodes.1)?;
            let then = self.statement_or_null(body)?;
            tail = Some(Box::new(Stmt::If {
                cond,
                then: Box::new(then),
                otherwise: tail,
                span: espan,
            }));
        }
        Some(Stmt::If {
            cond,
            then: Box::new(then),
            otherwise: tail,
            span,
        })
    }

    fn cond_predicate(&mut self, cp: &sv::CondPredicate) -> Option<Expr> {
        let items = cp.nodes.0.contents();
        if items.len() != 1 {
            self.unsupported(100, cp, "'&&&' in a condition");
            return None;
        }
        match items[0] {
            sv::ExpressionOrCondPattern::Expression(e) => self.expr(e),
            sv::ExpressionOrCondPattern::CondPattern(p) => {
                self.unsupported(100, p.as_ref(), "pattern match in a condition");
                None
            }
        }
    }

    fn case_statement(&mut self, c: &sv::CaseStatement, span: Span) -> Option<Stmt> {
        match c {
            sv::CaseStatement::Normal(n) => {
                let kind = match &n.nodes.1 {
                    sv::CaseKeyword::Case(_) => CaseKind::Case,
                    sv::CaseKeyword::Casez(_) => CaseKind::Casez,
                    sv::CaseKeyword::Casex(_) => CaseKind::Casex,
                };
                let expr = self.expr(&n.nodes.2.nodes.1.nodes.0)?;
                let mut items = Vec::new();
                let mut default = None;
                for ci in std::iter::once(&n.nodes.3).chain(n.nodes.4.iter()) {
                    match ci {
                        sv::CaseItem::NonDefault(nd) => {
                            let ispan = self.span(nd.as_ref());
                            let mut labels = Vec::new();
                            for cie in nd.nodes.0.contents() {
                                labels.push(self.expr(&cie.nodes.0)?);
                            }
                            let body = self.statement_or_null(&nd.nodes.2)?;
                            items.push(CaseItem {
                                labels,
                                body,
                                span: ispan,
                            });
                        }
                        sv::CaseItem::Default(d) => {
                            if default.is_some() {
                                let dspan = self.span(d.as_ref());
                                self.err(100, dspan, "case statement has more than one default");
                            }
                            default = Some(Box::new(self.statement_or_null(&d.nodes.2)?));
                        }
                    }
                }
                Some(Stmt::Case {
                    kind,
                    expr,
                    items,
                    default,
                    span,
                })
            }
            sv::CaseStatement::Inside(i) => {
                self.unsupported(116, i.as_ref(), "case inside");
                None
            }
            sv::CaseStatement::Matches(m) => {
                self.unsupported(100, m.as_ref(), "case matches");
                None
            }
        }
    }

    // ---------------------------------------------------------------------
    // Lvalues
    // ---------------------------------------------------------------------

    fn var_lvalue(&mut self, lv: &sv::VariableLvalue) -> Option<Expr> {
        match lv {
            sv::VariableLvalue::Identifier(i) => {
                if i.nodes.0.as_ref().is_some_and(|q| !self.text(q).is_empty()) {
                    self.unsupported(114, i.as_ref(), "scoped name");
                    return None;
                }
                let base = self.hier_ident(&i.nodes.1.nodes.0)?;
                self.select(base, &i.nodes.2)
            }
            sv::VariableLvalue::Lvalue(l) => {
                let span = self.span(l.as_ref());
                let mut parts = Vec::new();
                for p in l.nodes.0.nodes.1.contents() {
                    parts.push(self.var_lvalue(p)?);
                }
                Some(Expr {
                    kind: ExprKind::Concat(parts),
                    span,
                })
            }
            other => {
                self.unsupported(100, other, "assignment pattern or streaming target");
                None
            }
        }
    }

    fn net_lvalue(&mut self, lv: &sv::NetLvalue) -> Option<Expr> {
        match lv {
            sv::NetLvalue::Identifier(i) => {
                let span = self.span(&i.nodes.0);
                let name = self.ident(&i.nodes.0);
                if name.contains('.') || name.contains("::") {
                    self.err(
                        100,
                        span,
                        format!(
                            "unsupported SystemVerilog construct: hierarchical reference '{name}'"
                        ),
                    );
                    return None;
                }
                let base = Expr {
                    kind: ExprKind::Ident(name),
                    span,
                };
                self.cselect(base, &i.nodes.1)
            }
            sv::NetLvalue::Lvalue(l) => {
                let span = self.span(l.as_ref());
                let mut parts = Vec::new();
                for p in l.nodes.0.nodes.1.contents() {
                    parts.push(self.net_lvalue(p)?);
                }
                Some(Expr {
                    kind: ExprKind::Concat(parts),
                    span,
                })
            }
            sv::NetLvalue::Pattern(p) => {
                self.unsupported(100, p.as_ref(), "assignment pattern target");
                None
            }
        }
    }

    fn hier_ident(&mut self, h: &sv::HierarchicalIdentifier) -> Option<Expr> {
        let span = self.span(h);
        let rooted = h.nodes.0.as_ref().is_some_and(|r| !self.text(r).is_empty());
        if rooted || !h.nodes.1.is_empty() {
            let t = self.text(h);
            self.err(
                100,
                span,
                format!("unsupported SystemVerilog construct: hierarchical reference '{t}'"),
            );
            return None;
        }
        Some(Expr {
            kind: ExprKind::Ident(self.ident(&h.nodes.2)),
            span,
        })
    }

    fn select(&mut self, mut base: Expr, sel: &sv::Select) -> Option<Expr> {
        if sel.nodes.0.is_some() {
            self.unsupported(111, sel, "struct member select");
            return None;
        }
        for br in &sel.nodes.1.nodes.0 {
            let idx = self.expr(&br.nodes.1)?;
            let span = join(base.span, self.span(br));
            base = Expr {
                kind: ExprKind::Index(Box::new(base), Box::new(idx)),
                span,
            };
        }
        if let Some(psr) = &sel.nodes.2 {
            let span = join(base.span, self.span(psr));
            base = match &psr.nodes.1 {
                sv::PartSelectRange::ConstantRange(cr) => Expr {
                    kind: ExprKind::Part(
                        Box::new(base),
                        Box::new(self.cexpr(&cr.nodes.0)?),
                        Box::new(self.cexpr(&cr.nodes.2)?),
                    ),
                    span,
                },
                sv::PartSelectRange::IndexedRange(ir) => {
                    let up = self.text(&ir.nodes.1) == "+:";
                    Expr {
                        kind: ExprKind::IndexedPart {
                            base: Box::new(base),
                            start: Box::new(self.expr(&ir.nodes.0)?),
                            width: Box::new(self.cexpr(&ir.nodes.2)?),
                            up,
                        },
                        span,
                    }
                }
            };
        }
        Some(base)
    }

    fn cselect(&mut self, mut base: Expr, sel: &sv::ConstantSelect) -> Option<Expr> {
        if sel.nodes.0.is_some() {
            self.unsupported(111, sel, "struct member select");
            return None;
        }
        for br in &sel.nodes.1.nodes.0 {
            let idx = self.cexpr(&br.nodes.1)?;
            let span = join(base.span, self.span(br));
            base = Expr {
                kind: ExprKind::Index(Box::new(base), Box::new(idx)),
                span,
            };
        }
        if let Some(psr) = &sel.nodes.2 {
            let span = join(base.span, self.span(psr));
            base = match &psr.nodes.1 {
                sv::ConstantPartSelectRange::ConstantRange(cr) => Expr {
                    kind: ExprKind::Part(
                        Box::new(base),
                        Box::new(self.cexpr(&cr.nodes.0)?),
                        Box::new(self.cexpr(&cr.nodes.2)?),
                    ),
                    span,
                },
                sv::ConstantPartSelectRange::ConstantIndexedRange(ir) => {
                    let up = self.text(&ir.nodes.1) == "+:";
                    Expr {
                        kind: ExprKind::IndexedPart {
                            base: Box::new(base),
                            start: Box::new(self.cexpr(&ir.nodes.0)?),
                            width: Box::new(self.cexpr(&ir.nodes.2)?),
                            up,
                        },
                        span,
                    }
                }
            };
        }
        Some(base)
    }

    // ---------------------------------------------------------------------
    // Expressions
    // ---------------------------------------------------------------------

    fn expr(&mut self, e: &sv::Expression) -> Option<Expr> {
        let mut toks = Vec::new();
        self.flatten(e, &mut toks)?;
        self.reparse(toks)
    }

    fn cexpr(&mut self, e: &sv::ConstantExpression) -> Option<Expr> {
        let mut toks = Vec::new();
        self.cflatten(e, &mut toks)?;
        self.reparse(toks)
    }

    fn flatten(&mut self, e: &sv::Expression, out: &mut Vec<Tok>) -> Option<()> {
        match e {
            sv::Expression::Binary(b) => {
                self.flatten(&b.nodes.0, out)?;
                let span = self.span(&b.nodes.1);
                let op = self.binary_op(&b.nodes.1, span)?;
                out.push(Tok::Op(op));
                self.flatten(&b.nodes.3, out)
            }
            sv::Expression::ConditionalExpression(c) => {
                let items = c.nodes.0.nodes.0.contents();
                if items.len() != 1 {
                    self.unsupported(100, &c.nodes.0, "'&&&' in a condition");
                    return None;
                }
                match items[0] {
                    sv::ExpressionOrCondPattern::Expression(p) => self.flatten(p, out)?,
                    sv::ExpressionOrCondPattern::CondPattern(p) => {
                        self.unsupported(100, p.as_ref(), "pattern match in a condition");
                        return None;
                    }
                }
                let then = self.expr(&c.nodes.3)?;
                out.push(Tok::Question(then));
                self.flatten(&c.nodes.5, out)
            }
            sv::Expression::Primary(p) => {
                let e = self.primary(p)?;
                out.push(Tok::Operand(e));
                Some(())
            }
            sv::Expression::Unary(u) => {
                let span = self.span(u.as_ref());
                let op = self.unary_op(&u.nodes.0)?;
                let operand = self.primary(&u.nodes.2)?;
                out.push(Tok::Operand(Expr {
                    kind: ExprKind::Unary(op, Box::new(operand)),
                    span,
                }));
                Some(())
            }
            sv::Expression::IncOrDecExpression(i) => {
                self.unsupported(116, i.as_ref(), "'++' / '--'");
                None
            }
            sv::Expression::OperatorAssignment(o) => {
                self.unsupported(116, o.as_ref(), "assignment inside an expression");
                None
            }
            sv::Expression::InsideExpression(i) => {
                self.unsupported(116, i.as_ref(), "inside operator");
                None
            }
            sv::Expression::TaggedUnionExpression(t) => {
                self.unsupported(111, t.as_ref(), "tagged union expression");
                None
            }
        }
    }

    fn cflatten(&mut self, e: &sv::ConstantExpression, out: &mut Vec<Tok>) -> Option<()> {
        match e {
            sv::ConstantExpression::Binary(b) => {
                self.cflatten(&b.nodes.0, out)?;
                let span = self.span(&b.nodes.1);
                let op = self.binary_op(&b.nodes.1, span)?;
                out.push(Tok::Op(op));
                self.cflatten(&b.nodes.3, out)
            }
            sv::ConstantExpression::Ternary(t) => {
                self.cflatten(&t.nodes.0, out)?;
                let then = self.cexpr(&t.nodes.3)?;
                out.push(Tok::Question(then));
                self.cflatten(&t.nodes.5, out)
            }
            sv::ConstantExpression::ConstantPrimary(p) => {
                let e = self.cprimary(p)?;
                out.push(Tok::Operand(e));
                Some(())
            }
            sv::ConstantExpression::Unary(u) => {
                let span = self.span(u.as_ref());
                let op = self.unary_op(&u.nodes.0)?;
                let operand = self.cprimary(&u.nodes.2)?;
                out.push(Tok::Operand(Expr {
                    kind: ExprKind::Unary(op, Box::new(operand)),
                    span,
                }));
                Some(())
            }
            sv::ConstantExpression::Inside(i) => {
                self.unsupported(116, i.as_ref(), "inside operator");
                None
            }
        }
    }

    /// Re-parse a flattened chain with IEEE 1800 precedence.
    fn reparse(&mut self, toks: Vec<Tok>) -> Option<Expr> {
        let mut p = Reparser { toks, pos: 0 };
        let e = p.ternary();
        if e.is_none() || p.pos != p.toks.len() {
            self.err(
                2,
                Span::new(self.file_id, 0, 1, 1, 0),
                "malformed expression",
            );
            return None;
        }
        e
    }

    fn unary_op(&mut self, op: &sv::UnaryOperator) -> Option<UnaryOp> {
        let t = self.text(op);
        Some(match t.as_str() {
            "+" => UnaryOp::Plus,
            "-" => UnaryOp::Neg,
            "~" => UnaryOp::Not,
            "!" => UnaryOp::LogNot,
            "&" => UnaryOp::RedAnd,
            "|" => UnaryOp::RedOr,
            "^" => UnaryOp::RedXor,
            "~&" => UnaryOp::RedNand,
            "~|" => UnaryOp::RedNor,
            "~^" | "^~" => UnaryOp::RedXnor,
            _ => {
                self.unsupported(100, op, &format!("unary operator '{t}'"));
                return None;
            }
        })
    }

    fn binary_op(&mut self, op: &sv::BinaryOperator, span: Span) -> Option<BinaryOp> {
        let t = self.text(op);
        Some(match t.as_str() {
            "+" => BinaryOp::Add,
            "-" => BinaryOp::Sub,
            "*" => BinaryOp::Mul,
            "/" => BinaryOp::Div,
            "%" => BinaryOp::Mod,
            "**" => BinaryOp::Pow,
            "&" => BinaryOp::And,
            "|" => BinaryOp::Or,
            "^" => BinaryOp::Xor,
            "~^" | "^~" => BinaryOp::Xnor,
            "&&" => BinaryOp::LogAnd,
            "||" => BinaryOp::LogOr,
            "==" => BinaryOp::Eq,
            "!=" => BinaryOp::Ne,
            "<" => BinaryOp::Lt,
            "<=" => BinaryOp::Le,
            ">" => BinaryOp::Gt,
            ">=" => BinaryOp::Ge,
            "<<" => BinaryOp::Shl,
            ">>" => BinaryOp::Shr,
            "<<<" => BinaryOp::AShl,
            ">>>" => BinaryOp::AShr,
            "===" | "!==" => {
                self.err(
                    204,
                    span,
                    format!("'{t}' compares x/z and is not supported in synthesizable code"),
                );
                return None;
            }
            "==?" | "!=?" => {
                self.err(
                    100,
                    span,
                    format!("unsupported SystemVerilog construct: wildcard equality '{t}'"),
                );
                return None;
            }
            _ => {
                self.err(
                    100,
                    span,
                    format!("unsupported SystemVerilog construct: operator '{t}'"),
                );
                return None;
            }
        })
    }

    fn literal_number<'a, T: Into<sv::RefNodes<'a>> + Copy>(&mut self, node: T) -> Option<Expr> {
        let span = self.span(node);
        let text = self.text(node);
        match parse_literal(&text) {
            Ok(lit) => Some(Expr {
                kind: ExprKind::Literal(lit),
                span,
            }),
            Err(LiteralError::TooWide { size, .. }) => {
                let digits = text.split_once('\'').map_or(text.as_str(), |(_, d)| d);
                self.err(
                    702,
                    span,
                    format!("literal '{digits} does not fit in {size} bits"),
                );
                None
            }
            Err(LiteralError::ZeroSize(_)) => {
                self.err(703, span, format!("literal '{text}' has width 0"));
                None
            }
            Err(LiteralError::Malformed(_)) => {
                self.err(
                    100,
                    span,
                    format!("unsupported SystemVerilog construct: number '{text}'"),
                );
                None
            }
        }
    }

    fn primary_literal(&mut self, pl: &sv::PrimaryLiteral) -> Option<Expr> {
        match pl {
            sv::PrimaryLiteral::Number(n) => match n.as_ref() {
                sv::Number::IntegralNumber(i) => self.literal_number(i.as_ref()),
                sv::Number::RealNumber(r) => {
                    self.unsupported(115, r.as_ref(), "type 'real' is not synthesizable");
                    None
                }
            },
            sv::PrimaryLiteral::UnbasedUnsizedLiteral(u) => {
                let span = self.span(u.as_ref());
                let t = self.text(u.as_ref());
                let bit = match t.as_str() {
                    "'0" => FillBit::Zero,
                    "'1" => FillBit::One,
                    "'x" | "'X" => FillBit::X,
                    _ => FillBit::Z,
                };
                Some(Expr {
                    kind: ExprKind::Fill(bit),
                    span,
                })
            }
            sv::PrimaryLiteral::TimeLiteral(t) => {
                self.unsupported(106, t.as_ref(), "time literal is not supported");
                None
            }
            sv::PrimaryLiteral::StringLiteral(s) => {
                self.unsupported(115, s.as_ref(), "type 'string' is not synthesizable");
                None
            }
        }
    }

    fn primary(&mut self, p: &sv::Primary) -> Option<Expr> {
        let span = self.span(p);
        match p {
            sv::Primary::PrimaryLiteral(pl) => self.primary_literal(pl),
            sv::Primary::Hierarchical(h) => {
                if h.nodes.0.as_ref().is_some_and(|q| !self.text(q).is_empty()) {
                    self.unsupported(114, h.as_ref(), "scoped name");
                    return None;
                }
                let base = self.hier_ident(&h.nodes.1)?;
                self.select(base, &h.nodes.2)
            }
            sv::Primary::Concatenation(c) => {
                if c.nodes.1.is_some() {
                    self.unsupported(100, c.as_ref(), "select on a concatenation");
                    return None;
                }
                let mut parts = Vec::new();
                for e in c.nodes.0.nodes.0.nodes.1.contents() {
                    parts.push(self.expr(e)?);
                }
                Some(Expr {
                    kind: ExprKind::Concat(parts),
                    span,
                })
            }
            sv::Primary::MultipleConcatenation(m) => {
                if m.nodes.1.is_some() {
                    self.unsupported(100, m.as_ref(), "select on a concatenation");
                    return None;
                }
                let (count, cat) = &m.nodes.0.nodes.0.nodes.1;
                let count = self.expr(count)?;
                let mut parts = Vec::new();
                for e in cat.nodes.0.nodes.1.contents() {
                    parts.push(self.expr(e)?);
                }
                Some(Expr {
                    kind: ExprKind::Replicate(Box::new(count), parts),
                    span,
                })
            }
            sv::Primary::FunctionSubroutineCall(f) => self.call(&f.nodes.0, span),
            sv::Primary::MintypmaxExpression(m) => match &m.nodes.0.nodes.1 {
                sv::MintypmaxExpression::Expression(e) => self.expr(e),
                other => {
                    self.unsupported(100, other, "min:typ:max expression");
                    None
                }
            },
            sv::Primary::Cast(c) => {
                let inner = self.expr(&c.nodes.2.nodes.1)?;
                self.cast(&c.nodes.0, inner, span)
            }
            sv::Primary::StreamingConcatenation(s) => {
                self.unsupported(116, s.as_ref(), "streaming operator");
                None
            }
            sv::Primary::AssignmentPatternExpression(a) => {
                self.unsupported(100, a.as_ref(), "assignment pattern");
                None
            }
            other => {
                let t = self.text(other);
                self.unsupported(100, other, &format!("expression '{t}'"));
                None
            }
        }
    }

    fn cprimary(&mut self, p: &sv::ConstantPrimary) -> Option<Expr> {
        let span = self.span(p);
        match p {
            sv::ConstantPrimary::PrimaryLiteral(pl) => self.primary_literal(pl),
            sv::ConstantPrimary::PsParameter(pp) => {
                let name = self.ident(&pp.nodes.0);
                if name.contains("::") {
                    self.unsupported(114, &pp.nodes.0, "package-scoped parameter");
                    return None;
                }
                let base = Expr {
                    kind: ExprKind::Ident(name),
                    span: self.span(&pp.nodes.0),
                };
                self.cselect(base, &pp.nodes.1)
            }
            sv::ConstantPrimary::GenvarIdentifier(g) => Some(Expr {
                kind: ExprKind::Ident(self.ident(g.as_ref())),
                span,
            }),
            sv::ConstantPrimary::FormalPort(fp) => {
                let base = Expr {
                    kind: ExprKind::Ident(self.ident(&fp.nodes.0)),
                    span: self.span(&fp.nodes.0),
                };
                self.cselect(base, &fp.nodes.1)
            }
            sv::ConstantPrimary::Enum(e) => {
                self.unsupported(114, e.as_ref(), "scoped enum label");
                None
            }
            sv::ConstantPrimary::Concatenation(c) => {
                if c.nodes.1.is_some() {
                    self.unsupported(100, c.as_ref(), "select on a concatenation");
                    return None;
                }
                let mut parts = Vec::new();
                for e in c.nodes.0.nodes.0.nodes.1.contents() {
                    parts.push(self.cexpr(e)?);
                }
                Some(Expr {
                    kind: ExprKind::Concat(parts),
                    span,
                })
            }
            sv::ConstantPrimary::MultipleConcatenation(m) => {
                if m.nodes.1.is_some() {
                    self.unsupported(100, m.as_ref(), "select on a concatenation");
                    return None;
                }
                let (count, cat) = &m.nodes.0.nodes.0.nodes.1;
                let count = self.cexpr(count)?;
                let mut parts = Vec::new();
                for e in cat.nodes.0.nodes.1.contents() {
                    parts.push(self.cexpr(e)?);
                }
                Some(Expr {
                    kind: ExprKind::Replicate(Box::new(count), parts),
                    span,
                })
            }
            sv::ConstantPrimary::ConstantFunctionCall(f) => self.call(&f.nodes.0.nodes.0, span),
            sv::ConstantPrimary::MintypmaxExpression(m) => match &m.nodes.0.nodes.1 {
                sv::ConstantMintypmaxExpression::Unary(e) => self.cexpr(e),
                other => {
                    self.unsupported(100, other, "min:typ:max expression");
                    None
                }
            },
            sv::ConstantPrimary::ConstantCast(c) => {
                let inner = self.cexpr(&c.nodes.2.nodes.1)?;
                self.cast(&c.nodes.0, inner, span)
            }
            sv::ConstantPrimary::Specparam(s) => {
                self.unsupported(119, s.as_ref(), "specparam");
                None
            }
            other => {
                let t = self.text(other);
                self.unsupported(100, other, &format!("expression '{t}'"));
                None
            }
        }
    }

    fn cast(&mut self, ct: &sv::CastingType, inner: Expr, span: Span) -> Option<Expr> {
        match ct {
            sv::CastingType::ConstantPrimary(cp) => {
                let size = self.cprimary(cp)?;
                Some(Expr {
                    kind: ExprKind::SizeCast(Box::new(size), Box::new(inner)),
                    span,
                })
            }
            sv::CastingType::Signing(s) => Some(Expr {
                kind: ExprKind::SignCast(
                    matches!(s.as_ref(), sv::Signing::Signed(_)),
                    Box::new(inner),
                ),
                span,
            }),
            sv::CastingType::SimpleType(st) => {
                // `W'(x)` where `W` is a parameter can parse as a type cast.
                let t = self.text(st.as_ref());
                if t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !is_type_keyword(&t)
                {
                    let size = Expr {
                        kind: ExprKind::Ident(t),
                        span: self.span(st.as_ref()),
                    };
                    return Some(Expr {
                        kind: ExprKind::SizeCast(Box::new(size), Box::new(inner)),
                        span,
                    });
                }
                self.unsupported(100, st.as_ref(), &format!("type cast '{t}'(...)"));
                None
            }
            other => {
                self.unsupported(100, other, "cast");
                None
            }
        }
    }

    fn call(&mut self, sc: &sv::SubroutineCall, span: Span) -> Option<Expr> {
        match sc {
            sv::SubroutineCall::SystemTfCall(s) => {
                let (name, args): (String, Vec<Expr>) = match s.as_ref() {
                    sv::SystemTfCall::ArgOptionl(a) => {
                        let name = self.text(&a.nodes.0);
                        let mut args = Vec::new();
                        if let Some(p) = &a.nodes.1 {
                            match &p.nodes.1 {
                                sv::ListOfArguments::Ordered(o) => {
                                    for e in o.nodes.0.contents().into_iter().flatten() {
                                        args.push(self.expr(e)?);
                                    }
                                }
                                sv::ListOfArguments::Named(n) => {
                                    self.unsupported(100, n.as_ref(), "named arguments");
                                    return None;
                                }
                            }
                        }
                        (name, args)
                    }
                    sv::SystemTfCall::ArgExpression(a) => {
                        let name = self.text(&a.nodes.0);
                        let mut args = Vec::new();
                        for e in a.nodes.1.nodes.1.0.contents().into_iter().flatten() {
                            args.push(self.expr(e)?);
                        }
                        (name, args)
                    }
                    sv::SystemTfCall::ArgDataType(a) => {
                        let name = self.text(&a.nodes.0);
                        if name != "$bits" {
                            self.unsupported(
                                118,
                                &a.nodes.0,
                                &format!("system task '{name}' is not supported"),
                            );
                            return None;
                        }
                        let dt = &a.nodes.1.nodes.1.0;
                        let ty = self.data_type(dt)?;
                        return Some(Expr {
                            kind: ExprKind::BitsOfType(ty),
                            span,
                        });
                    }
                };
                match name.as_str() {
                    "$clog2" | "$signed" | "$unsigned" | "$bits" => {
                        if args.len() != 1 {
                            self.err(100, span, format!("'{name}' takes one argument"));
                            return None;
                        }
                        Some(Expr {
                            kind: ExprKind::SysCall(name, args),
                            span,
                        })
                    }
                    _ => {
                        self.err(118, span, format!("system task '{name}' is not supported"));
                        None
                    }
                }
            }
            sv::SubroutineCall::TfCall(t) => {
                // `sv-parser` reads a bare name such as `WIDTH` as a call with
                // no arguments. That is an identifier.
                if t.nodes.1.is_empty() && t.nodes.2.is_none() {
                    let name = self.ident(&t.nodes.0);
                    if !name.contains("::") && !name.contains('.') {
                        return Some(Expr {
                            kind: ExprKind::Ident(name),
                            span,
                        });
                    }
                }
                self.unsupported(109, t.as_ref(), "function call");
                None
            }
            other => {
                self.unsupported(100, other, "method call");
                None
            }
        }
    }
}

fn is_type_keyword(t: &str) -> bool {
    matches!(
        t,
        "int"
            | "integer"
            | "logic"
            | "bit"
            | "reg"
            | "byte"
            | "shortint"
            | "longint"
            | "real"
            | "shortreal"
            | "realtime"
            | "time"
            | "string"
    )
}

fn join(a: Span, b: Span) -> Span {
    if a.file_id != b.file_id || b.offset < a.offset {
        return a;
    }
    Span {
        len: b.offset + b.len - a.offset,
        ..a
    }
}

/// Precedence-climbing parser over a flattened operator chain.
struct Reparser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Reparser {
    fn ternary(&mut self) -> Option<Expr> {
        let cond = self.binary(0)?;
        if let Some(Tok::Question(_)) = self.toks.get(self.pos) {
            let Tok::Question(then) =
                std::mem::replace(&mut self.toks[self.pos], Tok::Op(BinaryOp::Add))
            else {
                unreachable!()
            };
            self.pos += 1;
            let els = self.ternary()?;
            let span = join(cond.span, els.span);
            return Some(Expr {
                kind: ExprKind::Cond(Box::new(cond), Box::new(then), Box::new(els)),
                span,
            });
        }
        Some(cond)
    }

    fn operand(&mut self) -> Option<Expr> {
        match self.toks.get_mut(self.pos) {
            Some(t @ Tok::Operand(_)) => {
                let Tok::Operand(e) = std::mem::replace(t, Tok::Op(BinaryOp::Add)) else {
                    unreachable!()
                };
                self.pos += 1;
                Some(e)
            }
            _ => None,
        }
    }

    fn binary(&mut self, min_prec: u8) -> Option<Expr> {
        let mut lhs = self.operand()?;
        while let Some(Tok::Op(op)) = self.toks.get(self.pos) {
            let op = *op;
            let prec = op.precedence();
            if prec < min_prec {
                break;
            }
            self.pos += 1;
            let next_min = if op.right_assoc() { prec } else { prec + 1 };
            let rhs = self.binary(next_min)?;
            let span = join(lhs.span, rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
                span,
            };
        }
        Some(lhs)
    }
}
