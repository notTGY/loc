mod cli;

use clap::Parser;
use cli::{Cli, FrontendKind};
use loc::{color_enabled, scan, ClocFrontend, Frontend, JsonFrontend, ScanOptions, TreeFrontend};
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if is_broken_pipe(&err) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "loc: {err}");
            ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(err: &loc::Error) -> bool {
    match err {
        loc::Error::Io(io_err) => io_err.kind() == io::ErrorKind::BrokenPipe,
        loc::Error::Json(json_err) => json_err.io_error_kind() == Some(io::ErrorKind::BrokenPipe),
        loc::Error::Message(_) => false,
    }
}

fn run(cli: Cli) -> loc::Result<()> {
    let report = scan(&ScanOptions {
        path: cli.path,
        include_lockfiles: cli.include_lockfiles,
    })?;

    for warning in &report.warnings {
        let _ = writeln!(
            io::stderr(),
            "loc: warning: {}: {}",
            warning.path.display(),
            warning.message
        );
    }

    let stdout = io::stdout();
    let mut out = stdout.lock();
    match cli.frontend {
        FrontendKind::Cloc => ClocFrontend {
            sort: cli.sort.into(),
        }
        .render(&report, &mut out)?,
        FrontendKind::Tree => TreeFrontend {
            color: color_enabled(cli.no_color, stdout.is_terminal()),
        }
        .render(&report, &mut out)?,
        FrontendKind::Json => JsonFrontend.render(&report, &mut out)?,
    }

    if cli.strict && !report.warnings.is_empty() {
        return Err(loc::Error::Message(
            "strict mode: walk or read warnings occurred".to_string(),
        ));
    }
    Ok(())
}
