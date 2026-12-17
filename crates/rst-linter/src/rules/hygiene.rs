//! File hygiene: whitespace, line endings and line length.

use lsdocs_rst::lines::TAB_WIDTH;
use lsdocs_rst::nodes::Kind;

use super::{Rule, finding, newline, raw_lines};
use crate::{Context, Edit, Finding, Severity, Span};

/// `trailing-whitespace`.
pub(crate) struct TrailingWhitespace;

impl Rule for TrailingWhitespace {
    fn name(&self) -> &'static str {
        "trailing-whitespace"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        for (start, line) in raw_lines(cx.source) {
            let trimmed = line.trim_end_matches([' ', '\t']);
            if trimmed.len() < line.len() {
                let span = Span {
                    start: start + trimmed.len(),
                    end: start + line.len(),
                };
                out.push(finding(
                    self.name(),
                    span,
                    "trailing whitespace: remove it".into(),
                    Some(("remove the trailing whitespace", vec![edit(span, "")])),
                ));
            }
        }
        out
    }
}

/// `tab-indent`.
pub(crate) struct TabIndent;

impl Rule for TabIndent {
    fn name(&self) -> &'static str {
        "tab-indent"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        for (start, line) in raw_lines(cx.source) {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            let indent_text = &line[..indent];
            if !indent_text.contains('\t') {
                continue;
            }
            let mut column = 0;
            for c in indent_text.chars() {
                column = if c == '\t' {
                    (column / TAB_WIDTH + 1) * TAB_WIDTH
                } else {
                    column + 1
                };
            }
            let span = Span {
                start,
                end: start + indent,
            };
            out.push(finding(
                self.name(),
                span,
                "indented with a tab: indent with spaces".into(),
                Some(("indent with spaces", vec![edit(span, &" ".repeat(column))])),
            ));
        }
        out
    }
}

/// `crlf`.
pub(crate) struct Crlf;

impl Rule for Crlf {
    fn whole_file(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "crlf"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        cx.source
            .match_indices('\r')
            .map(|(i, _)| {
                let span = Span {
                    start: i,
                    end: i + 1,
                };
                // A lone CR ends a line too (old Mac endings): keep the break.
                let lone = cx.source.as_bytes().get(i + 1) != Some(&b'\n');
                let (message, fix, text) = if lone {
                    (
                        "lone carriage return: use LF line endings",
                        "use an LF line ending",
                        "\n",
                    )
                } else {
                    (
                        "carriage return: use LF line endings",
                        "use an LF line ending",
                        "",
                    )
                };
                finding(
                    self.name(),
                    span,
                    message.into(),
                    Some((fix, vec![edit(span, text)])),
                )
            })
            .collect()
    }
}

/// `final-newline`.
pub(crate) struct FinalNewline;

impl Rule for FinalNewline {
    fn whole_file(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "final-newline"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        if cx.source.is_empty() || cx.source.ends_with('\n') {
            return Vec::new();
        }
        let end = cx.source.len();
        let span = Span { start: end, end };
        vec![finding(
            self.name(),
            span,
            "no newline at the end of the file: end it with one".into(),
            Some(("add a final newline", vec![edit(span, newline(cx.source))])),
        )]
    }
}

/// `line-length`.
pub(crate) struct LineLength;

/// `line-length`'s default `max`.
const MAX_LINE: usize = 79;

impl Rule for LineLength {
    fn whole_file(&self) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "line-length"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let max = cx
            .options
            .get("max")
            .and_then(toml::Value::as_integer)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(MAX_LINE);
        let literal: Vec<Span> = cx
            .doc
            .descendants()
            .filter(|e| e.kind == Kind::LiteralBlock)
            .filter_map(|e| e.span)
            .collect();
        let mut out = Vec::new();
        for (start, line) in raw_lines(cx.source) {
            let length = line.chars().count();
            let text = line.trim();
            if length <= max
                || !text.contains(char::is_whitespace)
                || text.contains("http://")
                || text.contains("https://")
                || text.starts_with(".. _")
                || literal
                    .iter()
                    .any(|s| s.start < start + line.len() && start < s.end)
            {
                continue;
            }
            out.push(finding(
                self.name(),
                Span {
                    start,
                    end: start + line.len(),
                },
                format!("line is {length} characters long: wrap it at {max}"),
                None,
            ));
        }
        out
    }
}

fn edit(span: Span, text: &str) -> Edit {
    Edit {
        span,
        text: text.to_owned(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::{Config, Span, apply_fixes, lint};

    pub(crate) fn check(text: &str, rule: &str) -> (Vec<Span>, String) {
        check_with(text, rule, &Config::default())
    }

    fn check_with(text: &str, rule: &str, config: &Config) -> (Vec<Span>, String) {
        let doc = lsdocs_rst::parse(text);
        let findings: Vec<_> = lint(text, &doc, config)
            .into_iter()
            .filter(|f| f.rule == rule)
            .collect();
        let spans = findings.iter().map(|f| f.span).collect();
        (spans, apply_fixes(text, &findings).0)
    }

    pub(crate) fn fixed(text: &str, rule: &str) -> (usize, String) {
        let (spans, fixed) = check(text, rule);
        (spans.len(), fixed)
    }

    fn span(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    #[test]
    fn trailing_whitespace() {
        assert_eq!(
            check("Text  \n", "trailing-whitespace"),
            (vec![span(4, 6)], "Text\n".to_owned())
        );
    }

    #[test]
    fn tab_indent() {
        let (spans, fixed) = check(".. note::\n\n\tBody.\n", "tab-indent");
        assert_eq!(spans.len(), 1);
        assert_eq!(fixed, ".. note::\n\n        Body.\n");
    }

    #[test]
    fn crlf() {
        assert_eq!(
            check("A\r\nB\r\n", "crlf"),
            (vec![span(1, 2), span(4, 5)], "A\nB\n".to_owned())
        );
    }

    #[test]
    fn lone_carriage_return_becomes_a_newline() {
        assert_eq!(check("A\rB\n", "crlf").1, "A\nB\n");
    }

    #[test]
    fn crlf_files_get_crlf_insertions() {
        assert_eq!(check("A\r\nB", "final-newline").1, "A\r\nB\r\n");
        let (config, _) = Config::from_toml("[rules]\ncrlf = false\n").unwrap();
        assert_eq!(
            check_with(
                "Title\r\n=====\r\nText.\r\n",
                "blank-line-around-block",
                &config
            )
            .1,
            "Title\r\n=====\r\n\r\nText.\r\n"
        );
    }

    #[test]
    fn final_newline() {
        assert_eq!(
            check("Text", "final-newline"),
            (vec![span(4, 4)], "Text\n".to_owned())
        );
        assert_eq!(check("", "final-newline").0, vec![]);
    }

    #[test]
    fn line_length() {
        let long = format!("{}\n", "word ".repeat(16).trim_end());
        assert_eq!(long.trim_end().len(), 79);
        assert!(check(&long, "line-length").0.is_empty());
        let longer = format!("{} more\n", long.trim_end());
        let (spans, fixed) = check(&longer, "line-length");
        assert_eq!(spans.len(), 1);
        assert_eq!(fixed, longer, "no fix");
        for exempt in [
            format!("{}\n", "x".repeat(90)),
            format!("See https://example.com/{}\n", "a ".repeat(40)),
            format!("Code::\n\n   {}\n", "x ".repeat(45)),
            format!(".. _target: https://example.com/{}\n", "x".repeat(80)),
        ] {
            assert!(check(&exempt, "line-length").0.is_empty(), "{exempt}");
        }
        let (config, _) = Config::from_toml("[rules]\nline-length = { max = 100 }\n").unwrap();
        assert!(check_with(&longer, "line-length", &config).0.is_empty());
    }

    #[test]
    fn spans_survive_multibyte_text() {
        assert_eq!(
            check("\u{e9}  \n", "trailing-whitespace"),
            (vec![span(2, 4)], "\u{e9}\n".to_owned())
        );
    }
}
