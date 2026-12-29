//! Shared scan report consumed by every frontend.

use crate::cognitive::{score_files, Distribution};
use crate::counter::LineStats;
use crate::walker::{walk_and_count, CountedFile, ScanOptions, ScanWarning};
use crate::Result;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// JSON schema version emitted by the `json` frontend.
pub const SCHEMA_VERSION: u32 = 1;

/// Complete scan result: repo stats, language totals, file tree, and load scores.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub root: String,
    pub stats: RepoStats,
    pub distribution: Distribution,
    pub languages: Vec<LanguageTotal>,
    pub files: Vec<FileReport>,
    pub tree: TreeNode,
    #[serde(skip)]
    pub warnings: Vec<ScanWarning>,
}

/// Aggregate blank / comment / code totals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct RepoStats {
    pub files: u64,
    pub blank: u64,
    pub comment: u64,
    pub code: u64,
}

/// Per-language rollup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanguageTotal {
    pub name: String,
    pub files: u64,
    pub blank: u64,
    pub comment: u64,
    pub code: u64,
}

/// Annotated file entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileReport {
    pub path: String,
    pub language: String,
    pub blank: u64,
    pub comment: u64,
    pub code: u64,
    pub cognitive_load: u8,
}

/// Directory or file node in the annotated tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TreeNode {
    Dir {
        name: String,
        files: u64,
        blank: u64,
        comment: u64,
        code: u64,
        children: Vec<TreeNode>,
    },
    File {
        name: String,
        path: String,
        language: String,
        blank: u64,
        comment: u64,
        code: u64,
        cognitive_load: u8,
    },
}

impl TreeNode {
    pub fn name(&self) -> &str {
        match self {
            Self::Dir { name, .. } | Self::File { name, .. } => name,
        }
    }

    pub fn code(&self) -> u64 {
        match self {
            Self::Dir { code, .. } | Self::File { code, .. } => *code,
        }
    }
}

/// Scan `options.path` and build a [`Report`].
pub fn scan(options: &ScanOptions) -> Result<Report> {
    let walked = walk_and_count(options)?;
    let mut report = build_report(&options.path, walked.files);
    report.warnings = walked.warnings;
    Ok(report)
}

fn build_report(root: &Path, counted: Vec<CountedFile>) -> Report {
    let code_counts: Vec<u64> = counted.iter().map(|f| f.stats.code).collect();
    let (distribution, scores) = score_files(&code_counts);

    let mut files = Vec::with_capacity(counted.len());
    let mut language_map: BTreeMap<&'static str, LanguageTotal> = BTreeMap::new();
    let mut stats = RepoStats::default();

    for (file, cognitive_load) in counted.into_iter().zip(scores) {
        let rel = relative_path(root, &file.path);
        let language = file.language.name();
        stats.files += 1;
        stats.blank += file.stats.blank;
        stats.comment += file.stats.comment;
        stats.code += file.stats.code;

        let entry = language_map
            .entry(language)
            .or_insert_with(|| LanguageTotal {
                name: language.to_string(),
                files: 0,
                blank: 0,
                comment: 0,
                code: 0,
            });
        entry.files += 1;
        entry.blank += file.stats.blank;
        entry.comment += file.stats.comment;
        entry.code += file.stats.code;

        files.push(FileReport {
            path: rel,
            language: language.to_string(),
            blank: file.stats.blank,
            comment: file.stats.comment,
            code: file.stats.code,
            cognitive_load,
        });
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));

    let mut languages: Vec<LanguageTotal> = language_map.into_values().collect();
    languages.sort_by(|a, b| b.code.cmp(&a.code).then_with(|| a.name.cmp(&b.name)));

    let root_name = display_root(root);
    let tree = if root.is_file() {
        files
            .first()
            .map(|file| TreeNode::File {
                name: file.path.clone(),
                path: file.path.clone(),
                language: file.language.clone(),
                blank: file.blank,
                comment: file.comment,
                code: file.code,
                cognitive_load: file.cognitive_load,
            })
            .unwrap_or_else(|| TreeNode::Dir {
                name: root_name.clone(),
                files: 0,
                blank: 0,
                comment: 0,
                code: 0,
                children: Vec::new(),
            })
    } else {
        build_tree(&root_name, &files)
    };

    Report {
        schema_version: SCHEMA_VERSION,
        root: root_name,
        stats,
        distribution,
        languages,
        files,
        tree,
        warnings: Vec::new(),
    }
}

fn display_root(root: &Path) -> String {
    if root.as_os_str() == "." {
        return ".".to_string();
    }
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string())
}

fn relative_path(root: &Path, path: &Path) -> String {
    let rel = if root.is_file() {
        path.file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| path.to_path_buf())
    } else {
        path.strip_prefix(root).unwrap_or(path).to_path_buf()
    };
    normalize_path(&rel)
}

fn normalize_path(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Default)]
struct DirBuilder {
    dirs: BTreeMap<String, DirBuilder>,
    files: BTreeMap<String, FileReport>,
}

fn build_tree(root_name: &str, files: &[FileReport]) -> TreeNode {
    let mut root = DirBuilder::default();
    for file in files {
        insert_file(&mut root, file);
    }
    finish_dir(root_name.to_string(), root)
}

fn insert_file(dir: &mut DirBuilder, file: &FileReport) {
    let parts: Vec<&str> = file.path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return;
    }
    insert_parts(dir, &parts, file);
}

fn insert_parts(dir: &mut DirBuilder, parts: &[&str], file: &FileReport) {
    if parts.len() == 1 {
        dir.files.insert(parts[0].to_string(), file.clone());
        return;
    }
    let child = dir.dirs.entry(parts[0].to_string()).or_default();
    insert_parts(child, &parts[1..], file);
}

fn finish_dir(name: String, builder: DirBuilder) -> TreeNode {
    let mut children = Vec::new();
    let mut files = 0;
    let mut totals = LineStats::default();

    for (child_name, child) in builder.dirs {
        let node = finish_dir(child_name, child);
        if let TreeNode::Dir {
            files: f,
            blank,
            comment,
            code,
            ..
        } = &node
        {
            files += *f;
            totals.blank += *blank;
            totals.comment += *comment;
            totals.code += *code;
        }
        children.push(node);
    }

    for (_, file) in builder.files {
        files += 1;
        totals.blank += file.blank;
        totals.comment += file.comment;
        totals.code += file.code;
        children.push(TreeNode::File {
            name: file
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&file.path)
                .to_string(),
            path: file.path,
            language: file.language,
            blank: file.blank,
            comment: file.comment,
            code: file.code,
            cognitive_load: file.cognitive_load,
        });
    }

    TreeNode::Dir {
        name,
        files,
        blank: totals.blank,
        comment: totals.comment,
        code: totals.code,
        children,
    }
}
