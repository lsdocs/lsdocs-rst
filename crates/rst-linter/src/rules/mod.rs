//! The rules, one module each group.

mod blank_lines;
mod hygiene;
mod markup;

use crate::{Context, Edit, Finding, Fix, Severity, Span};

/// A lint rule.
pub(crate) trait Rule: Sync {
    /// The rule's code, e.g. `trailing-whitespace`.
    fn name(&self) -> &'static str;
    /// Its severity unless the config sets one.
    fn default_severity(&self) -> Severity;
    /// The rule's findings in a document.
    fn check(&self, cx: &Context<'_>) -> Vec<Finding>;
    /// Whether the rule is about a whole file, so it skips fragments.
    fn whole_file(&self) -> bool {
        false
    }
}

/// Every rule code, implemented or not yet.
pub(crate) const KNOWN: &[&str] = &[
    "trailing-whitespace",
    "tab-indent",
    "crlf",
    "final-newline",
    "line-length",
    "blank-line-around-block",
    "blank-line-after-directive-header",
    "list-in-paragraph",
    "role-glued-to-text",
    "default-role",
    "heading-underline-length",
];

/// Every rule, in the order findings of equal position are reported.
pub(crate) static RULES: &[&dyn Rule] = &[
    &hygiene::TrailingWhitespace,
    &hygiene::TabIndent,
    &hygiene::Crlf,
    &hygiene::FinalNewline,
    &hygiene::LineLength,
    &blank_lines::AroundBlock,
    &blank_lines::AfterDirectiveHeader,
    &blank_lines::ListInParagraph,
    &markup::RoleGlued,
    &markup::DefaultRole,
    &markup::UnderlineLength,
];

/// The lines of `source` with their start offsets, without their line
/// endings (`\n`, and a `\r` before it).
pub(crate) fn raw_lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut start = 0;
    source.split_inclusive('\n').map(move |piece| {
        let at = start;
        start += piece.len();
        let line = piece.strip_suffix('\n').unwrap_or(piece);
        (at, line.strip_suffix('\r').unwrap_or(line))
    })
}

/// The line ending to insert in `source`: CRLF if it uses any, else LF
/// (the `crlf` rule, when on, then reports and fixes those too).
pub(crate) fn newline(source: &str) -> &'static str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// A finding at the rule's default severity (`lint` applies the
/// configured one), with one safe fix if `fix` is given.
pub(crate) fn finding(
    rule: &'static str,
    span: Span,
    message: String,
    fix: Option<(&str, Vec<Edit>)>,
) -> Finding {
    Finding {
        rule,
        severity: Severity::Warning,
        span,
        message,
        fixes: fix
            .map(|(message, edits)| Fix {
                message: message.to_owned(),
                edits,
                safe: true,
            })
            .into_iter()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_known_rule_is_registered() {
        let names: Vec<&str> = super::RULES.iter().map(|r| r.name()).collect();
        assert_eq!(names, super::KNOWN);
    }
}
