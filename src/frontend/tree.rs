//! File-tree frontend with cognitive-load badges and directory rollups.

use super::Frontend;
use crate::report::{Report, TreeNode};
use crate::Result;
use std::io::Write;

/// Box-drawing tree of files, code LOC, and `[1]`/`[2]`/`[3]` load badges.
#[derive(Debug, Clone, Copy, Default)]
pub struct TreeFrontend {
    pub color: bool,
}

impl Frontend for TreeFrontend {
    fn render(&self, report: &Report, out: &mut dyn Write) -> Result<()> {
        match &report.tree {
            TreeNode::Dir { name, code, .. } => {
                writeln!(out, "{name}  {code}")?;
            }
            TreeNode::File {
                name,
                code,
                cognitive_load,
                ..
            } => {
                let badge = format_badge(*cognitive_load, self.color);
                writeln!(out, "{name}  {code}  {badge}")?;
                return Ok(());
            }
        }

        if let TreeNode::Dir { children, .. } = &report.tree {
            let last = children.len().saturating_sub(1);
            for (idx, child) in children.iter().enumerate() {
                render_node(out, child, "", idx == last, self.color)?;
            }
        }
        Ok(())
    }
}

fn render_node(
    out: &mut dyn Write,
    node: &TreeNode,
    prefix: &str,
    is_last: bool,
    color: bool,
) -> Result<()> {
    let branch = if is_last { "└── " } else { "├── " };
    match node {
        TreeNode::Dir {
            name,
            code,
            children,
            ..
        } => {
            writeln!(out, "{prefix}{branch}{name}  {code}")?;
            let child_prefix = format!("{prefix}{}", if is_last { "    " } else { "│   " });
            let last = children.len().saturating_sub(1);
            for (idx, child) in children.iter().enumerate() {
                render_node(out, child, &child_prefix, idx == last, color)?;
            }
        }
        TreeNode::File {
            name,
            code,
            cognitive_load,
            ..
        } => {
            let badge = format_badge(*cognitive_load, color);
            writeln!(out, "{prefix}{branch}{name}  {code}  {badge}")?;
        }
    }
    Ok(())
}

fn format_badge(load: u8, color: bool) -> String {
    let label = format!("[{load}]");
    if !color {
        return label;
    }
    let code = match load {
        1 => "32",
        2 => "33",
        _ => "31",
    };
    format!("\x1b[{code}m{label}\x1b[0m")
}
