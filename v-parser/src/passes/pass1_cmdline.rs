//! Pass 1: the command line and `-f` file lists.

use std::path::{Path, PathBuf};

/// Input configuration from the command line and file lists.
#[derive(Debug, Clone)]
pub struct CmdOptions {
    pub files: Vec<PathBuf>,
    pub file_lists: Vec<PathBuf>,
    pub incdirs: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub lib_dirs: Vec<PathBuf>,
    pub lib_files: Vec<PathBuf>,
    pub top: Option<String>,
    pub threads: usize,
    pub single_unit: bool,
    /// Emit one `hw.module` per module instead of flattening into the top.
    pub keep_hierarchy: bool,
}

impl Default for CmdOptions {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            file_lists: Vec::new(),
            incdirs: Vec::new(),
            defines: Vec::new(),
            lib_dirs: Vec::new(),
            lib_files: Vec::new(),
            top: None,
            threads: num_cpus::get().min(32),
            single_unit: false,
            keep_hierarchy: false,
        }
    }
}

/// A source or library file, with a priority equal to its position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub priority: u32,
    pub is_library: bool,
}

/// Result of pass 1: ordered files and preprocessor configuration.
#[derive(Debug, Clone, Default)]
pub struct Pass1Output {
    pub file_entries: Vec<FileEntry>,
    pub incdirs: Vec<PathBuf>,
    pub defines: Vec<String>,
    pub lib_dirs: Vec<PathBuf>,
    pub top: Option<String>,
    pub single_unit: bool,
}

struct State {
    out: Pass1Output,
    priority: u32,
    visited: Vec<PathBuf>,
}

impl State {
    fn add_file(&mut self, path: PathBuf, is_library: bool) {
        if self.out.file_entries.iter().any(|e| e.path == path) {
            return;
        }
        self.out.file_entries.push(FileEntry {
            path,
            priority: self.priority,
            is_library,
        });
        self.priority += 1;
    }

    /// Expand a file list. Tokens: files, `+incdir+a+b`, `+define+K=V`,
    /// `-y dir`, `-v file`, `-f list` (nested lists are relative to the list
    /// that names them).
    fn expand(&mut self, list: &Path) -> std::io::Result<()> {
        let canonical = list.canonicalize().unwrap_or_else(|_| list.to_path_buf());
        if self.visited.contains(&canonical) {
            return Ok(());
        }
        self.visited.push(canonical);
        let content = std::fs::read_to_string(list)?;
        let base = list
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let rel = |t: &str| {
            let p = Path::new(t);
            if p.is_relative() {
                base.join(p)
            } else {
                p.to_path_buf()
            }
        };
        let mut toks = content
            .lines()
            .map(|l| l.split("//").next().unwrap_or(""))
            .flat_map(|l| l.split_whitespace())
            .filter(|t| !t.starts_with('#'))
            .map(str::to_string)
            .collect::<Vec<_>>()
            .into_iter();
        while let Some(t) = toks.next() {
            match t.as_str() {
                "-f" | "-F" => {
                    if let Some(n) = toks.next() {
                        self.expand(&rel(&n))?;
                    }
                }
                "-y" => {
                    if let Some(d) = toks.next() {
                        self.out.lib_dirs.push(rel(&d));
                    }
                }
                "-v" => {
                    if let Some(f) = toks.next() {
                        self.add_file(rel(&f), true);
                    }
                }
                _ => {
                    if let Some(inc) = t.strip_prefix("+incdir+") {
                        for part in inc.split('+').filter(|p| !p.is_empty()) {
                            self.out.incdirs.push(rel(part));
                        }
                    } else if let Some(def) = t.strip_prefix("+define+") {
                        self.out.defines.extend(def.split('+').map(str::to_string));
                    } else {
                        self.add_file(rel(&t), false);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Pass 1: expand file lists, and give each file a priority equal to its
/// position. Command-line files come first, then file-list files, then `-v`
/// library files.
pub fn run_pass1(options: &CmdOptions) -> std::io::Result<Pass1Output> {
    let mut st = State {
        out: Pass1Output {
            incdirs: options.incdirs.clone(),
            defines: options.defines.clone(),
            lib_dirs: options.lib_dirs.clone(),
            top: options.top.clone(),
            single_unit: options.single_unit,
            ..Default::default()
        },
        priority: 0,
        visited: Vec::new(),
    };
    for f in &options.files {
        st.add_file(f.clone(), false);
    }
    for l in &options.file_lists {
        st.expand(l)?;
    }
    for f in &options.lib_files {
        st.add_file(f.clone(), true);
    }
    Ok(st.out)
}
