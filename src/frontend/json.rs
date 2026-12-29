//! Stable, versioned JSON frontend for external tools.

use super::Frontend;
use crate::report::Report;
use crate::Result;
use std::io::Write;

/// Pretty-printed JSON with `"schema_version": 1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonFrontend;

impl Frontend for JsonFrontend {
    fn render(&self, report: &Report, out: &mut dyn Write) -> Result<()> {
        serde_json::to_writer_pretty(&mut *out, report)?;
        writeln!(out)?;
        Ok(())
    }
}
