//! Markup slips: markup the parser accepts but the author likely didn't
//! mean.

use lsdocs_rst::nodes::{Element, Kind};

use super::{Rule, finding, raw_lines};
use crate::{Context, Edit, Finding, Fix, Severity, Span};

/// Spans of the document's literal blocks, where markup isn't markup.
fn literal_spans(doc: &Element) -> Vec<Span> {
    doc.descendants()
        .filter(|e| matches!(e.kind, Kind::LiteralBlock | Kind::Comment | Kind::Literal))
        .filter_map(|e| e.span)
        .collect()
}

fn insert(at: usize, text: &str) -> Edit {
    Edit {
        span: Span { start: at, end: at },
        text: text.into(),
    }
}

/// `role-glued-to-text`.
pub(crate) struct RoleGlued;

/// Characters of a role name (and of a word glued to it).
fn role_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | ':')
}

impl Rule for RoleGlued {
    fn name(&self) -> &'static str {
        "role-glued-to-text"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let skip = literal_spans(cx.doc);
        let mut out = Vec::new();
        for (start, line) in raw_lines(cx.source) {
            for (idx, _) in line.match_indices(":`") {
                let pos = start + idx;
                if skip.iter().any(|s| s.start <= pos && pos < s.end) {
                    continue;
                }
                let run_start = line[..idx]
                    .char_indices()
                    .rev()
                    .take_while(|&(_, c)| role_char(c))
                    .last()
                    .map_or(idx, |(i, _)| i);
                let run = &line[run_start..idx];
                // `:name:` before the backtick: a role, unless glued.
                let mut role = run.starts_with(':') && run.len() >= 2;
                if !run.starts_with(':')
                    && let Some(word) = run.split(':').next().filter(|w| !w.is_empty())
                    && run.len() > word.len() + 1
                {
                    role = true;
                    let at = start + run_start + word.len();
                    out.push(finding(
                        self.name(),
                        Span {
                            start: at,
                            end: start + idx + 1,
                        },
                        "a role glued to the word before it isn't a role: put a space before it"
                            .into(),
                        Some(("insert a space", vec![insert(at, " ")])),
                    ));
                }
                if !role {
                    continue;
                }
                let open = idx + 2;
                if let Some(close) = line[open..].find('`').map(|i| open + i)
                    && line[close + 1..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphanumeric)
                {
                    let at = start + close + 1;
                    out.push(finding(
                        self.name(),
                        Span {
                            start: start + run_start,
                            end: at,
                        },
                        "a role glued to the word after it isn't a role: put a space after it"
                            .into(),
                        Some(("insert a space", vec![insert(at, " ")])),
                    ));
                }
            }
        }
        out
    }
}

/// `default-role`.
pub(crate) struct DefaultRole;

impl Rule for DefaultRole {
    fn name(&self) -> &'static str {
        "default-role"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        for e in cx
            .doc
            .descendants()
            .filter(|e| e.kind == Kind::TitleReference)
        {
            let Some(span) = e.span else { continue };
            let Some(text) = cx.source.get(span.start..span.end) else {
                continue;
            };
            let after = cx.source.get(span.end..).unwrap_or_default();
            let explicit = cx.source[..span.start].ends_with(':') || after.starts_with(':');
            if !text.starts_with('`') || text.starts_with("``") || explicit {
                continue;
            }
            out.push(Finding {
                fixes: vec![Fix {
                    message: "make it inline code".into(),
                    edits: vec![Edit {
                        span,
                        text: format!("``{}``", e.astext()),
                    }],
                    safe: false,
                }],
                ..finding(
                    self.name(),
                    span,
                    "single backticks make a title reference: use double backticks for code, or a role".into(),
                    None,
                )
            });
        }
        out
    }
}

/// `heading-underline-length`.
pub(crate) struct UnderlineLength;

/// The adornment character if `line` is an adornment line.
fn adornment(line: &str) -> Option<char> {
    let mut chars = line.trim_end().chars();
    let first = chars.next()?;
    (first.is_ascii_punctuation() && line.trim_end().len() >= 2 && chars.all(|c| c == first))
        .then_some(first)
}

impl Rule for UnderlineLength {
    fn name(&self) -> &'static str {
        "heading-underline-length"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let titles: Vec<usize> = cx
            .doc
            .descendants()
            .filter(|e| e.kind == Kind::Title)
            .filter_map(|e| e.span.map(|s| s.start))
            .collect();
        let lines: Vec<(usize, &str)> = raw_lines(cx.source).collect();
        let mut out = Vec::new();
        for (i, &(start, title)) in lines.iter().enumerate() {
            if !titles
                .iter()
                .any(|&t| start <= t && t < start + title.len().max(1))
            {
                continue;
            }
            // Display columns, as the parser measures titles.
            let width = lsdocs_rst::column_width(title.trim_end());
            // The line above is an overline only with the underline's
            // character and a blank line (or the start) before it:
            // otherwise it is the previous title's underline.
            let under = lines.get(i + 1).and_then(|&(_, l)| adornment(l));
            let over = i.checked_sub(1).filter(|&j| {
                adornment(lines[j].1).is_some_and(|c| Some(c) == under)
                    && j.checked_sub(1)
                        .is_none_or(|k| lines[k].1.trim().is_empty())
            });
            let mut edits = Vec::new();
            for j in [over, Some(i + 1)].into_iter().flatten() {
                let Some(&(at, line)) = lines.get(j) else {
                    continue;
                };
                if let Some(c) = adornment(line)
                    && line.trim_end().len() > width
                {
                    edits.push(Edit {
                        span: Span {
                            start: at,
                            end: at + line.trim_end().len(),
                        },
                        text: c.to_string().repeat(width),
                    });
                }
            }
            if let Some(first) = edits.first() {
                out.push(finding(
                    self.name(),
                    first.span,
                    "the adornment is longer than the title: make it as long as the title".into(),
                    Some(("match the title's length", edits)),
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::rules::hygiene::tests::fixed;
    use crate::{Config, apply_fixes, lint};

    #[test]
    fn role_glued_before() {
        assert_eq!(
            fixed("see:py:func:`f`.\n", "role-glued-to-text"),
            (1, "see :py:func:`f`.\n".to_owned())
        );
        assert_eq!(fixed("see :py:func:`f`.\n", "role-glued-to-text").0, 0);
    }

    #[test]
    fn role_glued_after() {
        assert_eq!(
            fixed(":code:`x`y\n", "role-glued-to-text"),
            (1, ":code:`x` y\n".to_owned())
        );
        assert_eq!(fixed(":code:`x`.\n", "role-glued-to-text").0, 0);
    }

    #[test]
    fn default_role() {
        let text = "Use `x` here.\n";
        let doc = lsdocs_rst::parse(text);
        let findings: Vec<_> = lint(text, &doc, &Config::default())
            .into_iter()
            .filter(|f| f.rule == "default-role")
            .collect();
        assert_eq!(findings.len(), 1);
        let fix = &findings[0].fixes[0];
        assert!(!fix.safe);
        assert_eq!(fix.edits[0].text, "``x``");
        assert_eq!(apply_fixes(text, &findings), (text.to_owned(), 0));
        assert_eq!(fixed("Use :code:`x` here.\n", "default-role").0, 0);
    }

    #[test]
    fn wide_titles_are_measured_in_columns() {
        assert_eq!(
            fixed(
                "\u{65e5}\u{672c}\u{8a9e}\n======\n",
                "heading-underline-length"
            )
            .0,
            0
        );
    }

    #[test]
    fn previous_underline_is_not_an_overline() {
        assert_eq!(
            fixed(
                "Section\n=======\nSub\n---------\n",
                "heading-underline-length"
            ),
            (1, "Section\n=======\nSub\n---\n".to_owned())
        );
    }

    #[test]
    fn no_role_fixes_in_literals_or_non_roles() {
        assert_eq!(fixed("Use ``a:`b`c`` here.\n", "role-glued-to-text").0, 0);
        assert_eq!(fixed("ratio 1:`x`y\n", "role-glued-to-text").0, 0);
    }

    #[test]
    fn heading_underline_length() {
        assert_eq!(
            fixed("Title\n=========\n", "heading-underline-length"),
            (1, "Title\n=====\n".to_owned())
        );
        assert_eq!(
            fixed("=========\nTitle\n=========\n", "heading-underline-length"),
            (1, "=====\nTitle\n=====\n".to_owned())
        );
        assert_eq!(fixed("Title\n===\n", "heading-underline-length").0, 0);
        assert_eq!(fixed("Title\n=====\n", "heading-underline-length").0, 0);
    }
}
