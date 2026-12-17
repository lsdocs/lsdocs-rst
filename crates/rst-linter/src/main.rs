//! The `rst-linter` command.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser as _, ValueEnum};
use lsdocs_rst::nodes::{AttrValue, Element, Kind};
use lsdocs_rst::{DirectoryLoader, Parser};
use rst_linter::{
    Config, Discovered, Finding, Severity, Suppressions, apply_fixes, config_for, lint,
};

/// Lints reStructuredText files.
#[derive(clap::Parser)]
#[command(version)]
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
    fixes: Vec<rst_linter::Fix>,
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(items) => {
            print(&items, args.format);
            let worst = args.level.severity();
            if items.iter().any(|i| i.severity <= worst) {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("rst-linter: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &Args) -> Result<Vec<Item>, String> {
    let fixed = match &args.config {
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (config, problems) =
                Config::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            Some(Discovered {
                config,
                files: vec![path.clone()],
                problems: problems
                    .into_iter()
                    .map(|p| format!("{}: {p}", path.display()))
                    .collect(),
                root: std::env::current_dir().map_err(|e| e.to_string())?,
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
        let walked = path.is_dir();
        let files = if walked {
            rst_files(&path)?
        } else {
            vec![path]
        };
        for file in files {
            let absolute =
                std::path::absolute(&file).map_err(|e| format!("{}: {e}", file.display()))?;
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
            items.extend(lint_file(&file, &found.config, args.fix)?);
        }
    }
    Ok(items)
}

/// The `*.rst` files under `dir`, skipping hidden directories.
fn rst_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if path.is_dir() && !hidden {
            out.extend(rst_files(&path)?);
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

fn lint_file(file: &Path, config: &Config, fix: bool) -> Result<Vec<Item>, String> {
    let error = |e: std::io::Error| format!("{}: {e}", file.display());
    let original = std::fs::read_to_string(file).map_err(error)?;
    let mut text = original.clone();
    let dir = file
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let parser = Parser::new()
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
            std::fs::write(file, &text).map_err(error)?;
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

fn print(items: &[Item], format: Format) {
    match format {
        Format::Text => {
            for i in items {
                let sev = severity_name(i.severity);
                println!(
                    "{}:{}:{}: {sev}[{}]: {}",
                    i.path, i.line, i.column, i.rule, i.message
                );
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
            println!("{}", serde_json::Value::Array(list));
        }
    }
}
