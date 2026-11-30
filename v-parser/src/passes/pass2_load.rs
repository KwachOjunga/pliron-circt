//! Pass 2: load every file.
//!
//! Files are read once and leaked to `'static`, as mold does: the text lives
//! for the whole run, and every later pass can borrow it from any thread
//! without reference counting.

use crate::passes::pass1_cmdline::FileEntry;
use crate::plan::{Diagnostic, FileId, SourceSpan};
use std::path::{Path, PathBuf};

/// A loaded file.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub file_id: FileId,
    pub path: PathBuf,
    pub text: &'static str,
    pub priority: u32,
    pub is_library: bool,
}

pub struct Pass2Output {
    pub files: Vec<LoadedFile>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Pass 2: read each file and give it a dense `FileId`.
pub fn run_pass2(entries: &[FileEntry]) -> Pass2Output {
    let mut files = Vec::with_capacity(entries.len());
    let mut diagnostics = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let file_id = FileId(idx as u32);
        match load_single_file(&entry.path) {
            Ok(text) => files.push(LoadedFile {
                file_id,
                path: entry.path.clone(),
                text,
                priority: entry.priority,
                is_library: entry.is_library,
            }),
            Err(err) => diagnostics.push(Diagnostic::error(
                1,
                SourceSpan::new(file_id, 0, 1, 1, 0),
                format!("cannot load file '{}': {err}", entry.path.display()),
            )),
        }
    }
    Pass2Output { files, diagnostics }
}

/// Read a file and leak its text.
pub fn load_single_file(path: &Path) -> std::io::Result<&'static str> {
    let text = std::fs::read_to_string(path)?;
    Ok(Box::leak(text.into_boxed_str()))
}

/// An in-memory source, for tests and library users.
pub fn load_in_memory_str(source: &str, name: &str, file_id: FileId, priority: u32) -> LoadedFile {
    LoadedFile {
        file_id,
        path: PathBuf::from(name),
        text: Box::leak(source.to_string().into_boxed_str()),
        priority,
        is_library: false,
    }
}
