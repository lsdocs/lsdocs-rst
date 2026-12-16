//! A reStructuredText linter whose findings carry fixes.
//!
//! Parse a document with [`lsdocs_rst`] (with whatever directives and
//! roles your project has), then call [`lint`] with its source and tree.
//! Each [`Finding`] names its rule, says what to write instead and, where
//! the fix is mechanical, carries the edits that make it; [`apply_fixes`]
//! applies them.

mod config;
mod fix;
mod rules;

pub use config::Config;
pub use fix::apply_fixes;
pub use lsdocs_rst::nodes::Span;

use lsdocs_rst::lines::Line;
use lsdocs_rst::nodes::Element;

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Most serious.
    Error,
    /// Probably a mistake.
    Warning,
    /// Worth knowing.
    Info,
    /// A suggestion.
    Hint,
}

/// A replacement of the text at `span` by `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// The bytes replaced.
    pub span: Span,
    /// What replaces them.
    pub text: String,
}

/// A way to fix a finding: edits applied together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What the fix does, e.g. "remove the trailing spaces".
    pub message: String,
    /// The edits; they don't overlap.
    pub edits: Vec<Edit>,
    /// Whether `--fix` may apply it unasked. Fixes that guess at intent
    /// are offered only.
    pub safe: bool,
}

/// A problem a rule found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The rule's code, e.g. `trailing-whitespace`.
    pub rule: &'static str,
    /// How serious it is.
    pub severity: Severity,
    /// Where it is.
    pub span: Span,
    /// What is wrong and what to write instead.
    pub message: String,
    /// Ways to fix it, the preferred first.
    pub fixes: Vec<Fix>,
}

/// What a rule sees.
// Read by the rules; none is registered until the first rule group.
#[allow(dead_code)]
pub(crate) struct Context<'a> {
    /// The document's text.
    pub source: &'a str,
    /// Its parsed tree.
    pub doc: &'a Element,
    /// Its lines, as the parser splits them.
    pub lines: Vec<Line>,
    /// The rule's options from the config.
    pub options: &'a toml::Table,
}

/// Lints a document: `source` is its text, `doc` the tree
/// [`lsdocs_rst`] parsed from it. Findings come sorted by position.
pub fn lint(source: &str, doc: &Element, config: &Config) -> Vec<Finding> {
    let lines = lsdocs_rst::lines::lines(source);
    let mut findings = Vec::new();
    for rule in rules::RULES {
        let name = rule.name();
        if !config.enabled(name) {
            continue;
        }
        let cx = Context {
            source,
            doc,
            lines: lines.clone(),
            options: config.options(name),
        };
        let severity = config.severity(name).unwrap_or(rule.default_severity());
        findings.extend(rule.check(&cx).into_iter().map(|mut f| {
            f.severity = severity;
            f
        }));
    }
    findings.sort_by_key(|f| (f.span.start, f.span.end));
    findings
}
