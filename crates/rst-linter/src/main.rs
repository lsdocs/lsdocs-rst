//! The `rst-linter` binary.

use std::process::ExitCode;

fn main() -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let code = rst_linter::cli::run(
        std::env::args_os().skip(1).collect(),
        &cwd,
        &mut std::io::stdout().lock(),
    );
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
