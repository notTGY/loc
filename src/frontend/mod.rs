//! Pluggable report frontends.

mod cloc;
mod json;
mod tree;

pub use cloc::{ClocFrontend, SortKey};
pub use json::JsonFrontend;
pub use tree::TreeFrontend;

use crate::report::Report;
use crate::Result;
use std::io::Write;

/// A renderer that consumes a shared [`Report`].
pub trait Frontend {
    fn render(&self, report: &Report, out: &mut dyn Write) -> Result<()>;
}

/// Returns true when ANSI color should be emitted.
pub fn color_enabled(no_color_flag: bool, stdout_is_tty: bool) -> bool {
    if no_color_flag {
        return false;
    }
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    stdout_is_tty
}
