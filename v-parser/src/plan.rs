//! Identifiers, source spans and diagnostics shared by every pass.
//!
//! Nothing here refers to `pliron::context::Context`, so these types move
//! freely between the parallel passes.

use std::fmt;

/// Dense identifier for a loaded file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FileId(pub u32);

impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "file#{}", self.0)
    }
}

/// Dense identifier for a top-level definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DefId(pub u32);

/// A location in an original source file (after mapping back through
/// `` `include `` and macro expansion).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceSpan {
    pub file_id: FileId,
    /// Byte offset in the file.
    pub offset: u32,
    /// 1-based line.
    pub line: u32,
    /// 1-based column, in bytes.
    pub column: u32,
    pub len: u32,
}

impl Default for SourceSpan {
    fn default() -> Self {
        Self::UNKNOWN
    }
}

impl SourceSpan {
    pub const UNKNOWN: Self = Self {
        file_id: FileId(u32::MAX),
        offset: 0,
        line: 0,
        column: 0,
        len: 0,
    };

    pub fn new(file_id: FileId, offset: u32, line: u32, column: u32, len: u32) -> Self {
        Self {
            file_id,
            offset,
            line,
            column,
            len,
        }
    }

    pub fn is_known(&self) -> bool {
        self.file_id.0 != u32::MAX
    }
}

/// Diagnostic severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagSeverity {
    Note,
    Warning,
    Error,
}

/// A stable diagnostic code from `docs/frontend_subset.md`, for example
/// `FE304`. Tests match codes, not message text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code(pub u16);

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FE{:03}", self.0)
    }
}

/// Codes used by the driver itself (file loading, the command line, IR
/// verification). They are outside the language contract.
pub mod codes {
    use super::Code;
    /// A file could not be read, or the command line is wrong.
    pub const IO: Code = Code(1);
    /// `sv-parser` rejected the text.
    pub const SYNTAX: Code = Code(2);
    /// The emitted IR failed a dialect verifier. This is an importer bug
    /// unless the message names a design-level rule such as a cycle.
    pub const VERIFY: Code = Code(3);
}

/// A compiler diagnostic with a precise source location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: DiagSeverity,
    pub code: Code,
    pub message: String,
    pub span: SourceSpan,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: u16, span: SourceSpan, message: impl Into<String>) -> Self {
        Self {
            severity: DiagSeverity::Error,
            code: Code(code),
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    pub fn note(code: u16, span: SourceSpan, message: impl Into<String>) -> Self {
        Self {
            severity: DiagSeverity::Note,
            code: Code(code),
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == DiagSeverity::Error
    }

    /// Render in the format of `docs/frontend_subset.md`, "Diagnostics".
    /// `file_name` maps a file id to a printable path.
    pub fn render(&self, file_name: &dyn Fn(FileId) -> String) -> String {
        let sev = match self.severity {
            DiagSeverity::Error => "error",
            DiagSeverity::Warning => "warning",
            DiagSeverity::Note => "note",
        };
        let mut out = format!("{sev}[{}]: {}\n", self.code, self.message);
        if self.span.is_known() {
            out.push_str(&format!(
                "  --> {}:{}:{}\n",
                file_name(self.span.file_id),
                self.span.line,
                self.span.column
            ));
        }
        for n in &self.notes {
            out.push_str(&format!("  = note: {n}\n"));
        }
        out
    }
}

impl PartialOrd for Diagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Diagnostic {
    /// File, then offset, then code and message: independent of thread count
    /// and of map iteration order.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.span
            .file_id
            .cmp(&other.span.file_id)
            .then(self.span.offset.cmp(&other.span.offset))
            .then(self.code.cmp(&other.code))
            .then(self.message.cmp(&other.message))
            .then(self.severity.cmp(&other.severity))
    }
}
