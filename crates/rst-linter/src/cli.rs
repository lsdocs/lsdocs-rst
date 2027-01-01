//! The `rst-linter` command line, for the binary and for parser-rst's
//! `rst-linter` plugin command.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{Parser as _, ValueEnum};
use lsdocs_rst::nodes::{AttrValue, Element, Kind};
use lsdocs_rst::{DirectoryLoader, Parser, Settings};

use crate::{Config, Discovered, Finding, Severity, Suppressions, apply_fixes, config_for, lint};

/// Lints reStructuredText files.
#[derive(clap::Parser)]
#[command(name = "rst-linter", version)]
struct Args {
    /// Files and directories to lint (directories are searched for
    /// `*.rst`). Default: the current directory.
    paths: Vec<PathBuf>,
    /// Use this config file instead of looking for `rst-linter.toml`.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Apply the findings' safe fixes to the files.
    #[arg(long)]
    fix: bool,
    /// Output format.
    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
    /// Exit with 1 when something at this severity or above is reported.
    #[arg(long, value_enum, default_value_t = Level::Warning)]
    level: Level,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum Level {
    Error,
    Warning,
    Info,
    Hint,
}

impl Level {
    fn severity(self) -> Severity {
        match self {
            Level::Error => Severity::Error,
            Level::Warning => Severity::Warning,
            Level::Info => Severity::Info,
            Level::Hint => Severity::Hint,
        }
    }
}

/// One reported item.
struct Item {
    path: String,
    line: usize,
    column: usize,
    severity: Severity,
    rule: String,
    message: String,
    fixes: Vec<crate::Fix>,
}

/// Runs `rst-linter` with `args` (without the program name), resolving
/// paths against `cwd` and writing the findings to `out`. Returns the exit
/// code: 0, 1 when something at `--level` or above is reported, 2 on an
/// error. `--help` and `--version` are written to `out` (exit 0); usage
/// errors go to stderr, as clap prints them (exit 2).
pub fn run(args: Vec<OsString>, cwd: &Path, out: &mut dyn Write) -> i32 {
    let args = match Args::try_parse_from(std::iter::once(OsString::from("rst-linter")).chain(args))
    {
        Ok(args) => args,
        Err(e) if e.use_stderr() => {
            let _ = e.print();
            return e.exit_code();
        }
        Err(e) => {
            let _ = write!(out, "{}", e.render());
            return e.exit_code();
        }
    };
    let result = collect(&args, cwd).and_then(|items| {
        print(&items, args.format, out).map_err(|e| e.to_string())?;
        Ok(items)
    });
    match result {
        Ok(items) => {
            let worst = args.level.severity();
            i32::from(items.iter().any(|i| i.severity <= worst))
        }
        Err(e) => {
            eprintln!("rst-linter: {e}");
            2
        }
    }
}

fn collect(args: &Args, cwd: &Path) -> Result<Vec<Item>, String> {
    let fixed = match &args.config {
        Some(path) => {
            let text = std::fs::read_to_string(cwd.join(path))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let (config, problems) =
                Config::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(Discovered {
                config,
                files: vec![path.clone()],
                problems: problems
                    .into_iter()
                    .map(|p| format!("{}: {p}", path.display()))
                    .collect(),
                root: cwd.to_path_buf(),
            })
        }
        None => None,
    };
    let paths = if args.paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        args.paths.clone()
    };
    let mut items = Vec::new();
    let mut reported = BTreeSet::new();
    for path in paths {
        let walked = cwd.join(&path).is_dir();
        let files = if walked {
            rst_files(cwd, &path)?
        } else {
            vec![path]
        };
        for file in files {
            let absolute = std::path::absolute(cwd.join(&file))
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let found = match &fixed {
                Some(d) => d.clone(),
                None => config_for(&absolute, true, None)?,
            };
            for problem in &found.problems {
                if reported.insert(problem.clone()) {
                    // Problems read `<file>: <message>`.
                    let (file, message) = problem.split_once(": ").unwrap_or(("", problem));
                    items.push(Item {
                        path: file.to_owned(),
                        line: 1,
                        column: 1,
                        severity: Severity::Warning,
                        rule: "config".into(),
                        message: message.to_owned(),
                        fixes: Vec::new(),
                    });
                }
            }
            if walked {
                let relative = absolute.strip_prefix(&found.root).unwrap_or(&absolute);
                let relative = relative.to_string_lossy().replace('\\', "/");
                if found.config.excluded(&relative) {
                    continue;
                }
            }
            items.extend(lint_file(cwd, &file, &found.config, args.fix)?);
        }
    }
    Ok(items)
}

/// The `*.rst` files under `dir` (relative to `cwd`, as given), skipping
/// hidden directories.
fn rst_files(cwd: &Path, dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(cwd.join(dir))
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| dir.join(e.file_name()))
        .collect();
    entries.sort();
    for path in entries {
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if cwd.join(&path).is_dir() && !hidden {
            out.extend(rst_files(cwd, &path)?);
        } else if path.extension().is_some_and(|e| e == "rst") {
            out.push(
                path.strip_prefix("./")
                    .map(Path::to_path_buf)
                    .unwrap_or(path),
            );
        }
    }
    Ok(out)
}

/// The most `--fix` passes over one file.
const FIX_PASSES: usize = 5;

fn lint_file(cwd: &Path, file: &Path, config: &Config, fix: bool) -> Result<Vec<Item>, String> {
    let error = |e: std::io::Error| format!("{}: {e}", file.display());
    let full = cwd.join(file);
    let original = std::fs::read_to_string(&full).map_err(error)?;
    let mut text = original.clone();
    let dir = full
        .parent()
        .map_or_else(|| cwd.to_path_buf(), Path::to_path_buf);
    let parser = Parser::new()
        .settings(Settings {
            // lsdocs' and Sphinx's admonitions have it.
            collapsible_admonitions: true,
            ..Settings::default()
        })
        .source(file.to_string_lossy())
        .keep_unknown_directives(true)
        .file_loader(DirectoryLoader::new(dir));
    if fix {
        for _ in 0..FIX_PASSES {
            let doc = parser.parse(&text);
            let (next, applied) = apply_fixes(&text, &lint(&text, &doc, config));
            if applied == 0 {
                break;
            }
            text = next;
        }
        if text != original {
            std::fs::write(&full, &text).map_err(error)?;
        }
    }
    let (doc, messages) = parser.parse_with_messages(&text);
    let suppressions = Suppressions::read(&text, &doc);
    let path = file.to_string_lossy().into_owned();
    let mut items: Vec<Item> = lint(&text, &doc, config)
        .into_iter()
        .map(|f| finding_item(&path, &text, f))
        .collect();
    for msg in &messages {
        if let Some(item) = message_item(&path, msg, &suppressions) {
            items.push(item);
        }
    }
    let mut seen = BTreeSet::new();
    for directive in doc
        .descendants()
        .filter(|e| e.kind == Kind::Other("directive".into()))
    {
        let Some(AttrValue::Str(name)) = directive.attributes.get("name") else {
            continue;
        };
        if suppressions.ignored_directives.iter().any(|d| d == name) || !seen.insert(name.clone()) {
            continue;
        }
        let (line, column) = directive.span.map_or((1, 1), |s| position(&text, s.start));
        items.push(Item {
            path: path.clone(),
            line,
            column,
            severity: Severity::Info,
            rule: "unknown-directive".into(),
            message: format!("unknown directive `{name}`: its content isn't checked"),
            fixes: Vec::new(),
        });
    }
    items.sort_by_key(|i| (i.line, i.column));
    Ok(items)
}

/// The 1-based line and column (in characters) of byte `offset`.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

fn finding_item(path: &str, text: &str, f: Finding) -> Item {
    let (line, column) = position(text, f.span.start);
    Item {
        path: path.to_owned(),
        line,
        column,
        severity: f.severity,
        rule: f.rule.to_owned(),
        message: f.message,
        fixes: f.fixes,
    }
}

/// A parser message, unless an rstcheck comment drops it.
fn message_item(path: &str, msg: &Element, suppressions: &Suppressions) -> Option<Item> {
    let level = match msg.attributes.get("level") {
        Some(AttrValue::Int(n)) => *n,
        _ => 2,
    };
    let text = msg
        .elements()
        .find(|c| c.kind == Kind::Paragraph)
        .map(Element::astext)
        .unwrap_or_default();
    let quoted = text.split('"').nth(1).unwrap_or_default();
    let dropped = (text.starts_with("Unknown interpreted text role")
        && suppressions.ignored_roles.iter().any(|r| r == quoted))
        || (text.starts_with("Undefined substitution referenced")
            && suppressions
                .ignored_substitutions
                .iter()
                .any(|s| s == quoted));
    if dropped {
        return None;
    }
    let line = match msg.attributes.get("line") {
        Some(AttrValue::Int(n)) if *n >= 1 => usize::try_from(*n).unwrap_or(1),
        _ => 1,
    };
    Some(Item {
        path: path.to_owned(),
        line,
        column: 1,
        severity: match level {
            ..=1 => Severity::Info,
            2 => Severity::Warning,
            _ => Severity::Error,
        },
        rule: "parser".into(),
        message: text,
        fixes: Vec::new(),
    })
}

fn severity_name(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
        Severity::Hint => "hint",
    }
}

fn print(items: &[Item], format: Format, out: &mut dyn Write) -> std::io::Result<()> {
    match format {
        Format::Text => {
            for i in items {
                let sev = severity_name(i.severity);
                writeln!(
                    out,
                    "{}:{}:{}: {sev}[{}]: {}",
                    i.path, i.line, i.column, i.rule, i.message
                )?;
            }
        }
        Format::Json => {
            let list: Vec<serde_json::Value> = items
                .iter()
                .map(|i| {
                    let fixes: Vec<serde_json::Value> = i
                        .fixes
                        .iter()
                        .map(|f| {
                            serde_json::json!({
                                "message": f.message,
                                "safe": f.safe,
                                "edits": f.edits.iter().map(|e| serde_json::json!({
                                    "start": e.span.start, "end": e.span.end, "text": e.text,
                                })).collect::<Vec<_>>(),
                            })
                        })
                        .collect();
                    serde_json::json!({
                        "path": i.path, "line": i.line, "column": i.column,
                        "severity": severity_name(i.severity), "rule": i.rule,
                        "message": i.message, "fixes": fixes,
                    })
                })
                .collect();
            writeln!(out, "{}", serde_json::Value::Array(list))?;
        }
    }
    out.flush()
}
