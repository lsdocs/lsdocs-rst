//! Linting documents with rst-linter: its config files, and its findings
//! as `lint` diagnostics.

use std::path::{Path, PathBuf};

use lsdocs_plugin_sdk::doctree::Span;
use lsdocs_plugin_sdk::protocol::{Diagnostic, Fix, Severity, TextEdit};
use lsdocs_rst::nodes::Element;
use rst_linter::{CONFIG_FILE, Config, Finding, Suppressions};

/// The project root, as the parent of the `.config` directory `config_dir`
/// names (`None` if it isn't one).
fn project_root(config_dir: &str) -> Option<PathBuf> {
    let dir = Path::new(config_dir);
    if dir.file_name()? != ".config" {
        return None;
    }
    dir.parent().map(Path::to_path_buf)
}

/// Every `rst-linter.toml` in the project (absolute paths, `/`
/// separators), and the root's whether or not it exists, so that editing,
/// adding or removing one changes the settings' cache key. Hidden
/// directories are skipped, as are `target`, `node_modules` and
/// directories tagged with `CACHEDIR.TAG`.
pub(crate) fn config_files(config_dir: &str) -> Vec<String> {
    let Some(root) = project_root(config_dir) else {
        return Vec::new();
    };
    let mut found = vec![root.join(CONFIG_FILE)];
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            // Hidden directories, build output and dependencies hold no
            // project configs and can be huge.
            if name.starts_with('.')
                || name == "target"
                || name == "node_modules"
                || path.join("CACHEDIR.TAG").is_file()
            {
                continue;
            }
            if path.is_dir() {
                if path.join(CONFIG_FILE).is_file() {
                    found.push(path.join(CONFIG_FILE));
                }
                stack.push(path);
            }
        }
    }
    found.sort();
    found
        .iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// The config for document `source` (relative to `source_dir`, or
/// absolute): the `rst-linter.toml` files from `root` down to its
/// directory. Problems (and a file that can't be read) come back as
/// messages; the default config stands in for a broken one.
pub(crate) fn config(
    root: Option<&str>,
    source_dir: Option<&str>,
    source: &str,
) -> (Config, Vec<String>) {
    let (Some(root), Some(source_dir)) = (root, source_dir) else {
        return (Config::default(), Vec::new());
    };
    let file = Path::new(source_dir).join(source);
    match rst_linter::config_for(&file, false, Some(Path::new(root))) {
        Ok(found) => (found.config, found.problems),
        Err(e) => (Config::default(), vec![e]),
    }
}

/// Lints `text` (parsed to `tree`) and appends the findings to
/// `diagnostics` as `lint` diagnostics, after dropping the parser
/// messages rstcheck comments ask to ignore.
pub(crate) fn lint(
    source: &str,
    text: &str,
    tree: &Element,
    config: &Config,
    fragment: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let suppressions = Suppressions::read(text, tree);
    diagnostics.retain(|d| !ignored(&d.message, &suppressions));
    diagnostics.extend(
        if fragment {
            rst_linter::lint_fragment(text, tree, config)
        } else {
            rst_linter::lint(text, tree, config)
        }
        .into_iter()
        .map(|f| diagnostic(source, f)),
    );
}

/// Whether rstcheck comments drop a parser message.
fn ignored(message: &str, suppressions: &Suppressions) -> bool {
    let quoted = message.split('"').nth(1).unwrap_or_default();
    (message.starts_with("Unknown interpreted text role")
        && suppressions.ignored_roles.iter().any(|r| r == quoted))
        || (message.starts_with("Undefined substitution referenced")
            && suppressions
                .ignored_substitutions
                .iter()
                .any(|s| s == quoted))
}

fn span(span: rst_linter::Span) -> Span {
    let at = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    Span::new(at(span.start), at(span.end))
}

fn diagnostic(source: &str, f: Finding) -> Diagnostic {
    Diagnostic {
        severity: match f.severity {
            rst_linter::Severity::Error => Severity::Error,
            rst_linter::Severity::Warning => Severity::Warning,
            rst_linter::Severity::Info => Severity::Info,
            rst_linter::Severity::Hint => Severity::Hint,
        },
        message: f.message,
        source: Some(source.to_owned()),
        span: Some(span(f.span)),
        code: Some(f.rule.to_owned()),
        fixes: f
            .fixes
            .into_iter()
            .map(|fix| Fix {
                message: fix.message,
                edits: fix
                    .edits
                    .into_iter()
                    .map(|e| TextEdit {
                        span: span(e.span),
                        text: e.text,
                    })
                    .collect(),
                safe: fix.safe,
            })
            .collect(),
        lint: true,
    }
}
