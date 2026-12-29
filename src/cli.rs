//! Command-line interface for the `loc` binary.

use clap::{Parser, ValueEnum};
use loc::SortKey;
use std::path::PathBuf;

/// Fast, `.gitignore`-aware lines-of-code counter.
#[derive(Debug, Parser)]
#[command(name = "loc", version, about, long_about = None)]
pub struct Cli {
    /// Directory or file to scan.
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Output frontend.
    #[arg(short, long, value_enum, default_value_t = FrontendKind::Cloc)]
    pub frontend: FrontendKind,

    /// Count lockfiles that are skipped by default.
    #[arg(long)]
    pub include_lockfiles: bool,

    /// Disable ANSI colors in the tree frontend.
    #[arg(long)]
    pub no_color: bool,

    /// Sort key for the cloc summary table.
    #[arg(long, value_enum, default_value_t = SortArg::Code)]
    pub sort: SortArg,

    /// Exit non-zero if any walk or read warning occurred.
    #[arg(long)]
    pub strict: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FrontendKind {
    Cloc,
    Tree,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortArg {
    Code,
    Files,
    Name,
}

impl From<SortArg> for SortKey {
    fn from(value: SortArg) -> Self {
        match value {
            SortArg::Code => Self::Code,
            SortArg::Files => Self::Files,
            SortArg::Name => Self::Name,
        }
    }
}
