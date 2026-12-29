//! Fast, `.gitignore`-aware lines-of-code counter with pluggable frontends.
//!
//! The library is the core engine. The `loc` binary is a thin CLI over the same
//! [`scan`] entry point and [`Frontend`] implementations. External tools can
//! embed this crate directly or consume `--frontend json`.

mod cognitive;
mod counter;
mod error;
mod language;
mod report;
mod walker;

pub mod frontend;

pub use cognitive::{
    distribution, score_files, score_one, Distribution, MEDIUM_FILE_CODE_LINES,
    SMALL_FILE_CODE_LINES,
};
pub use counter::{count_source, LineStats};
pub use error::{Error, Result};
pub use frontend::{color_enabled, ClocFrontend, Frontend, JsonFrontend, SortKey, TreeFrontend};
pub use language::{detect_language, is_lockfile_name, Language, LOCKFILE_NAMES};
pub use report::{scan, FileReport, LanguageTotal, RepoStats, Report, TreeNode, SCHEMA_VERSION};
pub use walker::{is_binary, walk_and_count, CountedFile, ScanOptions, ScanWarning, WalkOutput};
