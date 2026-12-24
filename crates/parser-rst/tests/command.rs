//! The `lsdocs-parser-rst` executable and its `rst-linter` command.
#![allow(clippy::unwrap_used)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lsdocs_plugin_sdk::protocol::{CommandParams, InitializeParams};
use lsdocs_plugin_sdk::testing;

/// A fresh directory for one test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("parser-rst-command")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn rst_linter_command_matches_the_binary() {
    // Not the test's own working directory: paths resolve against `cwd`.
    let d = dir("matches");
    fs::write(d.join("a.rst"), "Text  \n").unwrap();
    let words = args(&["--format", "json", "."]);

    let mut buf = Vec::new();
    let code = rst_linter::cli::run(words.iter().map(OsString::from).collect(), &d, &mut buf);
    assert_eq!(code, 1);
    let findings: serde_json::Value = serde_json::from_slice(&buf).unwrap();
    let findings = findings.as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0]["rule"], "trailing-whitespace");
    assert_eq!(findings[0]["path"], "a.rst");

    let plugin = lsdocs_parser_rst::plugin();
    assert!(
        plugin
            .commands()
            .iter()
            .any(|c| c.name == "rst-linter" && c.summary == "Lint reStructuredText files")
    );
    let setup = testing::setup(&plugin, InitializeParams::default());
    let ctx = testing::context(&setup);
    let result = plugin
        .run_command(
            CommandParams {
                name: "rst-linter".into(),
                args: words,
                cwd: d.to_string_lossy().into_owned(),
            },
            &ctx,
        )
        .unwrap();
    assert_eq!(result.exit_code, code);
}

#[test]
fn usage_errors_exit_2_and_help_exits_0() {
    let d = dir("usage");
    let mut buf = Vec::new();
    assert_eq!(
        rst_linter::cli::run(vec!["--no-such-flag".into()], &d, &mut buf),
        2
    );
    let mut help = Vec::new();
    assert_eq!(
        rst_linter::cli::run(vec!["--help".into()], &d, &mut help),
        0
    );
    assert!(String::from_utf8(help).unwrap().contains("--fix"));
}

fn exe(args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_lsdocs-parser-rst"))
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        out.status.code().unwrap(),
    )
}

#[test]
fn executable_reports_its_protocol() {
    let (out, code) = exe(&["--version"]);
    assert_eq!(code, 0);
    assert!(out.contains("parser-rst"), "{out}");
    assert!(out.contains("protocol 0.10.0"), "{out}");
}

#[test]
fn executable_runs_rst_linter() {
    let (out, code) = exe(&["rst-linter", "--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("--fix"), "{out}");
}
