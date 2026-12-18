//! `lsdocs-parser-rst`: the plugin as an executable. `run-plugin` serves
//! it; `rst-linter [args...]` runs its command.

use std::process::ExitCode;

fn main() -> ExitCode {
    lsdocs_plugin_sdk::main(lsdocs_parser_rst::plugin())
}
