//! Parallel `.gitignore`-aware repository walker.

use crate::counter::{count_source, LineStats};
use crate::language::{detect_language, is_lockfile_name, Language};
use crate::{Error, Result};
use ignore::{WalkBuilder, WalkState};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Options controlling a scan.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub path: PathBuf,
    pub include_lockfiles: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            path: PathBuf::from("."),
            include_lockfiles: false,
        }
    }
}

/// A recognized source file after counting.
#[derive(Debug, Clone)]
pub struct CountedFile {
    pub path: PathBuf,
    pub language: Language,
    pub stats: LineStats,
}

/// Non-fatal walk or read problem collected during a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanWarning {
    pub path: PathBuf,
    pub message: String,
}

/// Files counted by a walk plus any warnings encountered along the way.
#[derive(Debug, Clone)]
pub struct WalkOutput {
    pub files: Vec<CountedFile>,
    pub warnings: Vec<ScanWarning>,
}

/// Walk `options.path` and count every recognized, non-binary source file.
pub fn walk_and_count(options: &ScanOptions) -> Result<WalkOutput> {
    let root = &options.path;
    if !root.exists() {
        return Err(Error::Message(format!(
            "path not found: {}",
            root.display()
        )));
    }

    if root.is_file() {
        return count_explicit_file(root, options.include_lockfiles);
    }

    // Fail fast when the user-specified directory itself cannot be read.
    fs::read_dir(root)?;

    let collected = Mutex::new(Vec::new());
    let warnings = Mutex::new(Vec::new());
    let include_lockfiles = options.include_lockfiles;

    WalkBuilder::new(root)
        .hidden(false)
        .parents(true)
        .ignore(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| entry.file_name() != OsStr::new(".git"))
        .build_parallel()
        .run(|| {
            let collected = &collected;
            let warnings = &warnings;
            Box::new(move |result| {
                match result {
                    Ok(entry) => {
                        if let Some(err) = entry.error() {
                            warnings
                                .lock()
                                .expect("walk mutex")
                                .push(warning_from_ignore(entry.path(), err));
                        }
                        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
                            return WalkState::Continue;
                        }
                        match count_path(entry.path(), include_lockfiles) {
                            Ok(Some(file)) => {
                                collected.lock().expect("walk mutex").push(file);
                            }
                            Ok(None) => {}
                            Err(err) => {
                                warnings.lock().expect("walk mutex").push(ScanWarning {
                                    path: entry.path().to_path_buf(),
                                    message: err.to_string(),
                                });
                            }
                        }
                    }
                    Err(err) => {
                        warnings
                            .lock()
                            .expect("walk mutex")
                            .push(warning_from_ignore_error(&err));
                    }
                }
                WalkState::Continue
            })
        });

    let mut files = collected.into_inner().expect("walk mutex");
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut warnings = warnings.into_inner().expect("walk mutex");
    warnings.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.message.cmp(&b.message)));
    Ok(WalkOutput { files, warnings })
}

fn count_explicit_file(path: &Path, include_lockfiles: bool) -> Result<WalkOutput> {
    match count_path(path, include_lockfiles) {
        Ok(Some(file)) => Ok(WalkOutput {
            files: vec![file],
            warnings: Vec::new(),
        }),
        Ok(None) => Ok(WalkOutput {
            files: Vec::new(),
            warnings: Vec::new(),
        }),
        Err(err) => Err(Error::Io(err)),
    }
}

fn count_path(path: &Path, include_lockfiles: bool) -> std::io::Result<Option<CountedFile>> {
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
    if !include_lockfiles && is_lockfile_name(name) {
        return Ok(None);
    }

    let Some(language) = detect_language(path) else {
        return Ok(None);
    };
    let bytes = fs::read(path)?;
    if is_binary(&bytes) {
        return Ok(None);
    }
    let source = String::from_utf8_lossy(&bytes);
    Ok(Some(CountedFile {
        path: path.to_path_buf(),
        language,
        stats: count_source(language, &source),
    }))
}

fn warning_from_ignore(path: &Path, err: &ignore::Error) -> ScanWarning {
    ScanWarning {
        path: path.to_path_buf(),
        message: err.to_string(),
    }
}

fn warning_from_ignore_error(err: &ignore::Error) -> ScanWarning {
    ScanWarning {
        path: ignore_error_path(err).unwrap_or_else(|| PathBuf::from("<walk>")),
        message: err.to_string(),
    }
}

fn ignore_error_path(err: &ignore::Error) -> Option<PathBuf> {
    match err {
        ignore::Error::WithPath { path, .. } => Some(path.clone()),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            ignore_error_path(err)
        }
        ignore::Error::Loop { child, .. } => Some(child.clone()),
        ignore::Error::Partial(errs) => errs.iter().find_map(ignore_error_path),
        _ => None,
    }
}

/// NUL-byte sniff on the first 8 KiB, matching common VCS heuristics.
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|&b| b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nul_bytes_are_binary() {
        assert!(is_binary(b"hello\0world"));
        assert!(!is_binary(b"fn main() {}\n"));
        let mut late_nul = vec![b'a'; 9000];
        late_nul[9000 - 1] = 0;
        // NUL past the 8 KiB window is ignored by the sniff.
        assert!(!is_binary(&late_nul));
        late_nul[100] = 0;
        assert!(is_binary(&late_nul));
    }
}
