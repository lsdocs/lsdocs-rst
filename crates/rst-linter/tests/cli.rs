//! The `rst-linter` command.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh directory for one test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("rst-linter-cli")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs the command; returns stdout and the exit code.
fn run(cwd: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_rst-linter"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        out.status.code().unwrap(),
    )
}

#[test]
fn reports_and_exits_1() {
    let d = dir("reports");
    fs::write(d.join("a.rst"), "Text  \n").unwrap();
    let (out, code) = run(&d, &["a.rst"]);
    assert!(
        out.contains("a.rst:1:5: warning[trailing-whitespace]:"),
        "{out}"
    );
    assert_eq!(code, 1);
}

#[test]
fn level_error_exits_0() {
    let d = dir("level");
    fs::write(d.join("a.rst"), "Text  \n").unwrap();
    assert_eq!(run(&d, &["a.rst", "--level", "error"]).1, 0);
}

#[test]
fn fix_rewrites() {
    let d = dir("fix");
    fs::write(d.join("a.rst"), "Title\n=========\nText  \n").unwrap();
    let (out, code) = run(&d, &["--fix", "a.rst"]);
    assert_eq!(
        fs::read_to_string(d.join("a.rst")).unwrap(),
        "Title\n=====\n\nText\n"
    );
    assert_eq!(code, 0, "{out}");
}

#[test]
fn crlf_file_fixes_converge() {
    let d = dir("crlf");
    fs::write(d.join("a.rst"), "Title\r\n=========\r\nText  \r\n").unwrap();
    let (out, code) = run(&d, &["--fix", "a.rst"]);
    assert_eq!(
        fs::read_to_string(d.join("a.rst")).unwrap(),
        "Title\n=====\n\nText\n"
    );
    assert_eq!(code, 0, "{out}");
}

#[test]
fn nearest_config_wins() {
    let d = dir("cascade");
    fs::create_dir_all(d.join(".git")).unwrap();
    fs::create_dir_all(d.join("sub")).unwrap();
    fs::write(
        d.join("rst-linter.toml"),
        "[rules]\ntrailing-whitespace = false\n",
    )
    .unwrap();
    fs::write(
        d.join("sub/rst-linter.toml"),
        "[rules]\ntrailing-whitespace = true\n",
    )
    .unwrap();
    fs::write(d.join("b.rst"), "Text  \n").unwrap();
    fs::write(d.join("sub/a.rst"), "Text  \n").unwrap();
    let (out, _) = run(&d, &["."]);
    assert!(
        out.contains("a.rst:1:5: warning[trailing-whitespace]"),
        "{out}"
    );
    assert!(!out.contains("b.rst"), "{out}");
}

#[test]
fn excluded_paths_are_skipped() {
    let d = dir("exclude");
    fs::create_dir_all(d.join(".git")).unwrap();
    fs::create_dir_all(d.join("gen")).unwrap();
    fs::write(d.join("rst-linter.toml"), "exclude = [\"gen/**\"]\n").unwrap();
    fs::write(d.join("gen/a.rst"), "Text  \n").unwrap();
    assert_eq!(run(&d, &["."]), (String::new(), 0));
}

#[test]
fn config_problems_are_reported() {
    let d = dir("problems");
    fs::create_dir_all(d.join(".git")).unwrap();
    fs::write(d.join("rst-linter.toml"), "[rules]\nline-lenght = false\n").unwrap();
    fs::write(d.join("a.rst"), "Text\n").unwrap();
    let (out, code) = run(&d, &["a.rst"]);
    assert!(
        out.contains("rst-linter.toml:1:1: warning[config]: unknown rule `line-lenght`"),
        "{out}"
    );
    assert_eq!(code, 1);
}

#[test]
fn fix_leaves_clean_files_untouched() {
    let d = dir("clean");
    let file = d.join("a.rst");
    fs::write(&file, "Text.\n").unwrap();
    let mut perms = fs::metadata(&file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file, perms.clone()).unwrap();
    let (out, code) = run(&d, &["--fix", "a.rst"]);
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&file, perms).unwrap();
    assert_eq!(code, 0, "{out}");
}

#[test]
fn unknown_directive_is_info() {
    let d = dir("unknown");
    fs::write(d.join("a.rst"), ".. mermaid::\n\n   a --> b\n").unwrap();
    let (out, code) = run(&d, &["a.rst"]);
    assert_eq!(out.matches("info[unknown-directive]").count(), 1, "{out}");
    assert_eq!(code, 0);
}

#[test]
fn json_format() {
    let d = dir("json");
    fs::write(d.join("a.rst"), "Text  \n").unwrap();
    let (out, _) = run(&d, &["--format", "json", "a.rst"]);
    let items: serde_json::Value = serde_json::from_str(&out).unwrap();
    let item = &items[0];
    for key in [
        "path", "line", "column", "severity", "rule", "message", "fixes",
    ] {
        assert!(item.get(key).is_some(), "{key}: {out}");
    }
    assert_eq!(item["rule"], "trailing-whitespace");
    assert_eq!(item["column"], 5);
}

/// lsdocs' option of admonitions is no problem.
#[test]
fn collapsible_admonitions_are_fine() {
    let d = dir("collapsible");
    fs::write(
        d.join("a.rst"),
        ".. note::\n   :collapsible: open\n\n   Text.\n",
    )
    .unwrap();
    let (out, code) = run(&d, &["a.rst"]);
    assert_eq!((out.as_str(), code), ("", 0));
}
