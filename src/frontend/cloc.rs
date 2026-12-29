//! Default `cloc`-style summary table.

use super::Frontend;
use crate::report::{LanguageTotal, Report};
use crate::Result;
use std::io::Write;

/// Column used to sort the language table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Code,
    Files,
    Name,
}

/// Aligned `Language | Files | Blank | Comment | Code` table.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClocFrontend {
    pub sort: SortKey,
}

impl Frontend for ClocFrontend {
    fn render(&self, report: &Report, out: &mut dyn Write) -> Result<()> {
        let mut rows = report.languages.clone();
        match self.sort {
            SortKey::Code => {
                rows.sort_by(|a, b| b.code.cmp(&a.code).then_with(|| a.name.cmp(&b.name)))
            }
            SortKey::Files => {
                rows.sort_by(|a, b| b.files.cmp(&a.files).then_with(|| a.name.cmp(&b.name)))
            }
            SortKey::Name => rows.sort_by(|a, b| a.name.cmp(&b.name)),
        }

        let lang_width = rows
            .iter()
            .map(|r| r.name.len())
            .max()
            .unwrap_or(8)
            .max("Language".len())
            .max("Total".len());
        let files_width = col_width(rows.iter().map(|r| r.files), report.stats.files, "Files");
        let blank_width = col_width(rows.iter().map(|r| r.blank), report.stats.blank, "Blank");
        let comment_width = col_width(
            rows.iter().map(|r| r.comment),
            report.stats.comment,
            "Comment",
        );
        let code_width = col_width(rows.iter().map(|r| r.code), report.stats.code, "Code");

        let rule_width = lang_width + files_width + blank_width + comment_width + code_width + 8;
        let rule = "-".repeat(rule_width);

        writeln!(
            out,
            "{:<lang_width$}  {:>files_width$}  {:>blank_width$}  {:>comment_width$}  {:>code_width$}",
            "Language", "Files", "Blank", "Comment", "Code"
        )?;
        writeln!(out, "{rule}")?;

        for row in &rows {
            write_row(
                out,
                row,
                lang_width,
                files_width,
                blank_width,
                comment_width,
                code_width,
            )?;
        }

        writeln!(out, "{rule}")?;
        writeln!(
            out,
            "{:<lang_width$}  {:>files_width$}  {:>blank_width$}  {:>comment_width$}  {:>code_width$}",
            "Total",
            report.stats.files,
            report.stats.blank,
            report.stats.comment,
            report.stats.code
        )?;
        Ok(())
    }
}

fn write_row(
    out: &mut dyn Write,
    row: &LanguageTotal,
    lang_width: usize,
    files_width: usize,
    blank_width: usize,
    comment_width: usize,
    code_width: usize,
) -> Result<()> {
    writeln!(
        out,
        "{:<lang_width$}  {:>files_width$}  {:>blank_width$}  {:>comment_width$}  {:>code_width$}",
        row.name, row.files, row.blank, row.comment, row.code
    )?;
    Ok(())
}

fn col_width(values: impl Iterator<Item = u64>, total: u64, header: &str) -> usize {
    values
        .map(|v| v.to_string().len())
        .max()
        .unwrap_or(0)
        .max(total.to_string().len())
        .max(header.len())
}
