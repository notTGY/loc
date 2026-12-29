//! Language detection by file extension and special filenames.

use std::ffi::OsStr;
use std::path::Path;

/// Built-in languages recognized by `loc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Language {
    Rust,
    Go,
    C,
    Cpp,
    CHeader,
    Python,
    JavaScript,
    TypeScript,
    Jsx,
    Tsx,
    Zig,
    Java,
    Kotlin,
    Swift,
    Ruby,
    Php,
    Shell,
    Sql,
    Html,
    Css,
    Scss,
    Json,
    Yaml,
    Toml,
    Markdown,
    Dockerfile,
    Makefile,
    CMake,
    Lua,
    Nix,
    Protobuf,
    Lockfile,
}

impl Language {
    /// Human-readable language name used in reports.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::CHeader => "C/C++ Header",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Jsx => "JSX",
            Self::Tsx => "TSX",
            Self::Zig => "Zig",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
            Self::Swift => "Swift",
            Self::Ruby => "Ruby",
            Self::Php => "PHP",
            Self::Shell => "Shell",
            Self::Sql => "SQL",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Scss => "SCSS",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
            Self::Dockerfile => "Dockerfile",
            Self::Makefile => "Makefile",
            Self::CMake => "CMake",
            Self::Lua => "Lua",
            Self::Nix => "Nix",
            Self::Protobuf => "Protobuf",
            Self::Lockfile => "Lockfile",
        }
    }

    /// Comment and string syntax for this language.
    pub(crate) fn syntax(self) -> Syntax {
        match self {
            Self::Rust => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: true,
                strings: StringFamily::Rust,
            },
            Self::Go => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Go,
            },
            Self::C => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::CLike,
            },
            Self::Cpp | Self::CHeader => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Cpp,
            },
            Self::Python => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Python,
            },
            Self::JavaScript | Self::Jsx | Self::TypeScript | Self::Tsx => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::JavaScript,
            },
            Self::Zig => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::CLike,
            },
            Self::Java => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Java,
            },
            Self::Kotlin => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: true,
                strings: StringFamily::Java,
            },
            Self::Swift => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: true,
                strings: StringFamily::Swift,
            },
            Self::Ruby => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_RUBY,
                nested_blocks: false,
                strings: StringFamily::Ruby,
            },
            Self::Php => Syntax {
                line_comments: &["//", "#"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::JavaScript,
            },
            Self::Dockerfile | Self::Makefile | Self::CMake => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Quotes,
            },
            Self::Shell => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Shell,
            },
            Self::Yaml => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Yaml,
            },
            Self::Toml => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Toml,
            },
            Self::Sql => Syntax {
                line_comments: &["--"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Sql,
            },
            Self::Html => Syntax {
                line_comments: &[],
                blocks: BLOCK_HTML,
                nested_blocks: false,
                strings: StringFamily::Quotes,
            },
            Self::Css => Syntax {
                line_comments: &[],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Quotes,
            },
            Self::Scss => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Quotes,
            },
            Self::Json => Syntax {
                line_comments: &[],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Json,
            },
            Self::Markdown => Syntax {
                line_comments: &[],
                blocks: BLOCK_HTML,
                nested_blocks: false,
                strings: StringFamily::None,
            },
            Self::Lua => Syntax {
                line_comments: &["--"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Lua,
            },
            Self::Nix => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::Nix,
            },
            Self::Protobuf => Syntax {
                line_comments: &["//"],
                blocks: BLOCK_C,
                nested_blocks: false,
                strings: StringFamily::CLike,
            },
            Self::Lockfile => Syntax {
                line_comments: &["#"],
                blocks: BLOCK_NONE,
                nested_blocks: false,
                strings: StringFamily::Quotes,
            },
        }
    }
}

/// Block-comment delimiters.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Block {
    pub start: &'static str,
    pub end: &'static str,
    pub line_start_only: bool,
}

impl Block {
    pub const fn new(start: &'static str, end: &'static str) -> Self {
        Self {
            start,
            end,
            line_start_only: false,
        }
    }

    pub const fn line_start(start: &'static str, end: &'static str) -> Self {
        Self {
            start,
            end,
            line_start_only: true,
        }
    }
}

/// Per-language string literal rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StringFamily {
    None,
    Quotes,
    Json,
    CLike,
    Cpp,
    Go,
    Java,
    JavaScript,
    Swift,
    Rust,
    Python,
    Ruby,
    Sql,
    Nix,
    Toml,
    Shell,
    Yaml,
    Lua,
}

/// Language comment/string configuration consumed by the line counter.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Syntax {
    pub line_comments: &'static [&'static str],
    pub blocks: &'static [Block],
    pub nested_blocks: bool,
    pub strings: StringFamily,
}

const BLOCK_C: &[Block] = &[Block::new("/*", "*/")];
const BLOCK_HTML: &[Block] = &[Block::new("<!--", "-->")];
const BLOCK_RUBY: &[Block] = &[Block::line_start("=begin", "=end")];
const BLOCK_NONE: &[Block] = &[];

/// Lockfile names skipped unless `--include-lockfiles` is set.
pub const LOCKFILE_NAMES: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "uv.lock",
    "poetry.lock",
    "go.sum",
    "Gemfile.lock",
    "composer.lock",
    "Podfile.lock",
    "flake.lock",
];

/// Returns true when `name` is a known lockfile.
pub fn is_lockfile_name(name: &str) -> bool {
    LOCKFILE_NAMES.contains(&name)
}

/// Detect a language from a path. Unrecognized extensions return `None`.
pub fn detect_language(path: &Path) -> Option<Language> {
    if let Some(name) = path.file_name().and_then(OsStr::to_str) {
        if let Some(lang) = language_from_filename(name) {
            return Some(lang);
        }
        if is_lockfile_name(name) {
            return language_from_lockfile(name);
        }
    }

    let ext = path.extension().and_then(OsStr::to_str)?;
    language_from_extension(ext)
}

fn language_from_filename(name: &str) -> Option<Language> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "dockerfile" | "containerfile" => Some(Language::Dockerfile),
        "makefile" | "gnumakefile" => Some(Language::Makefile),
        "cmakelists.txt" => Some(Language::CMake),
        "gemfile" | "rakefile" | "podfile" | "vagrantfile" | "brewfile" | "guardfile"
        | "capfile" => Some(Language::Ruby),
        ".bashrc" | ".bash_profile" | ".bash_login" | ".profile" | ".zshrc" | ".zprofile"
        | ".zshenv" | "pkgbuild" => Some(Language::Shell),
        _ if lower.starts_with("dockerfile.") => Some(Language::Dockerfile),
        _ => None,
    }
}

fn language_from_lockfile(name: &str) -> Option<Language> {
    match name {
        "Cargo.lock" | "uv.lock" | "poetry.lock" => Some(Language::Toml),
        "package-lock.json" | "composer.lock" | "flake.lock" | "bun.lock" => Some(Language::Json),
        "pnpm-lock.yaml" | "Podfile.lock" => Some(Language::Yaml),
        "yarn.lock" | "Gemfile.lock" | "go.sum" => Some(Language::Lockfile),
        "bun.lockb" => None,
        _ => None,
    }
}

fn language_from_extension(ext: &str) -> Option<Language> {
    match ext.to_ascii_lowercase().as_str() {
        "rs" => Some(Language::Rust),
        "go" => Some(Language::Go),
        "c" => Some(Language::C),
        "cc" | "cpp" | "cxx" | "c++" => Some(Language::Cpp),
        "h" | "hh" | "hpp" | "hxx" | "h++" | "ipp" => Some(Language::CHeader),
        "py" | "pyi" | "pyw" => Some(Language::Python),
        "js" | "mjs" | "cjs" => Some(Language::JavaScript),
        "ts" | "mts" | "cts" => Some(Language::TypeScript),
        "jsx" => Some(Language::Jsx),
        "tsx" => Some(Language::Tsx),
        "zig" => Some(Language::Zig),
        "java" => Some(Language::Java),
        "kt" | "kts" => Some(Language::Kotlin),
        "swift" => Some(Language::Swift),
        "rb" | "rake" => Some(Language::Ruby),
        "php" | "php3" | "php4" | "php5" | "phtml" => Some(Language::Php),
        "sh" | "bash" | "zsh" | "ksh" => Some(Language::Shell),
        "sql" => Some(Language::Sql),
        "html" | "htm" => Some(Language::Html),
        "css" => Some(Language::Css),
        "scss" | "sass" => Some(Language::Scss),
        "json" => Some(Language::Json),
        "yaml" | "yml" => Some(Language::Yaml),
        "toml" => Some(Language::Toml),
        "md" | "markdown" => Some(Language::Markdown),
        "dockerfile" => Some(Language::Dockerfile),
        "mk" | "mak" => Some(Language::Makefile),
        "cmake" => Some(Language::CMake),
        "lua" => Some(Language::Lua),
        "nix" => Some(Language::Nix),
        "proto" => Some(Language::Protobuf),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn detects_extensions_and_special_filenames() {
        assert_eq!(
            detect_language(Path::new("src/lib.rs")),
            Some(Language::Rust)
        );
        assert_eq!(
            detect_language(Path::new("include/foo.h")),
            Some(Language::CHeader)
        );
        assert_eq!(
            detect_language(Path::new("Dockerfile")),
            Some(Language::Dockerfile)
        );
        assert_eq!(
            detect_language(Path::new("Makefile")),
            Some(Language::Makefile)
        );
        assert_eq!(
            detect_language(Path::new("CMakeLists.txt")),
            Some(Language::CMake)
        );
        assert_eq!(detect_language(Path::new("notes.xyz")), None);
        assert_eq!(detect_language(Path::new("README")), None);
    }

    #[test]
    fn lockfile_names_are_recognized() {
        assert!(is_lockfile_name("Cargo.lock"));
        assert!(is_lockfile_name("package-lock.json"));
        assert!(!is_lockfile_name("Cargo.toml"));
        assert_eq!(
            detect_language(Path::new("go.sum")),
            Some(Language::Lockfile)
        );
        assert_eq!(
            detect_language(Path::new("yarn.lock")),
            Some(Language::Lockfile)
        );
        assert_eq!(
            detect_language(Path::new("Gemfile.lock")),
            Some(Language::Lockfile)
        );
    }
}
