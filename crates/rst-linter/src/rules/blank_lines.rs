//! Blank lines around blocks and after directive headers.

use lsdocs_rst::nodes::{AttrValue, Element, Kind};

use super::{Rule, finding, newline, raw_lines};
use crate::{Context, Edit, Finding, Severity, Span};

/// Elements whose children are blocks separated by blank lines.
const CONTAINERS: &[Kind] = &[
    Kind::Document,
    Kind::Section,
    Kind::BlockQuote,
    Kind::ListItem,
    Kind::Definition,
];

/// Blocks that may sit right next to their neighbours.
const LOOSE: &[Kind] = &[
    Kind::Target,
    Kind::Comment,
    Kind::SubstitutionDefinition,
    Kind::SystemMessage,
];

/// The start of the line holding `offset`.
fn line_start(source: &str, offset: usize) -> usize {
    source
        .get(..offset)
        .and_then(|s| s.rfind('\n'))
        .map_or(0, |i| i + 1)
}

/// Whether the line before the one starting at `start` is blank (or
/// there is none).
fn blank_before(source: &str, start: usize) -> bool {
    if start == 0 {
        return true;
    }
    let before = &source[..start - 1];
    let prev = &before[line_start(source, start - 1)..];
    prev.trim().is_empty()
}

/// A finding with a fix inserting a blank line at `at`.
fn insert_blank(rule: &'static str, source: &str, at: usize, message: &str) -> Finding {
    finding(
        rule,
        Span { start: at, end: at },
        message.into(),
        Some((
            "insert a blank line",
            vec![Edit {
                span: Span { start: at, end: at },
                text: newline(source).into(),
            }],
        )),
    )
}

/// `blank-line-around-block`.
pub(crate) struct AroundBlock;

impl Rule for AroundBlock {
    fn name(&self) -> &'static str {
        "blank-line-around-block"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        let containers = std::iter::once(cx.doc)
            .chain(cx.doc.descendants())
            .filter(|e| CONTAINERS.contains(&e.kind));
        for container in containers {
            let blocks: Vec<&Element> = container.elements().collect();
            for pair in blocks.windows(2) {
                let (Some(a), Some(b)) = (pair[0].span, pair[1].span) else {
                    continue;
                };
                if LOOSE.contains(&pair[0].kind) || LOOSE.contains(&pair[1].kind) {
                    continue;
                }
                let at = line_start(cx.source, b.start);
                if at <= a.start || blank_before(cx.source, at) {
                    continue;
                }
                out.push(insert_blank(
                    self.name(),
                    cx.source,
                    at,
                    "no blank line before this block: put one between blocks",
                ));
            }
        }
        out
    }
}

/// Whether the directive whose header is the line at `start` (`rest`
/// follows its `.. `) takes an argument: then, as in docutils, the lines
/// right after the header are that argument, not content. A standard
/// directive says so in its spec; a directive the parser kept (unknown, or
/// declared by a plugin) by the argument it recorded.
fn takes_argument(doc: &Element, rest: &str, start: usize, len: usize) -> bool {
    let name = rest.split_once("::").map_or(rest, |(name, _)| name);
    if lsdocs_rst::standard_spec(name)
        .is_some_and(|spec| spec.required_arguments + spec.optional_arguments > 0)
    {
        return true;
    }
    doc.descendants()
        .filter(|e| e.kind == Kind::Other("directive".into()))
        .filter(|e| e.span.is_some_and(|s| s.start >= start && s.start < start + len))
        .any(|e| {
            e.attributes.get("argument").is_some()
                || matches!(
                    e.attributes.get("attrs"),
                    Some(AttrValue::Str(attrs)) if serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(attrs)
                        .is_ok_and(|m| m.contains_key("argument"))
                )
        })
}

/// `blank-line-after-directive-header`.
pub(crate) struct AfterDirectiveHeader;

impl Rule for AfterDirectiveHeader {
    fn name(&self) -> &'static str {
        "blank-line-after-directive-header"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        // Directive-like lines in literal blocks and comments are text.
        let skip: Vec<Span> = cx
            .doc
            .descendants()
            .filter(|e| matches!(e.kind, Kind::LiteralBlock | Kind::Comment))
            .filter_map(|e| e.span)
            .collect();
        let lines: Vec<(usize, &str)> = raw_lines(cx.source).collect();
        let mut out = Vec::new();
        for pair in lines.windows(2) {
            let (header_start, header) = pair[0];
            if skip
                .iter()
                .any(|s| s.start < header_start + header.len() && header_start < s.end)
            {
                continue;
            }
            let (next_start, next) = pair[1];
            let Some(rest) = header.trim_start().strip_prefix(".. ") else {
                continue;
            };
            let header_indent = header.len() - header.trim_start().len();
            let next_indent = next.len() - next.trim_start().len();
            let is_directive = !rest.starts_with('|')
                && rest
                    .split_once("::")
                    .is_some_and(|(name, after)| !name.contains(' ') && after.trim().is_empty());
            if is_directive
                && !next.trim().is_empty()
                && next_indent > header_indent
                && !next.trim_start().starts_with(':')
                && !takes_argument(cx.doc, rest, header_start, header.len())
            {
                out.push(insert_blank(
                    self.name(),
                    cx.source,
                    next_start,
                    "directive content starts right after its header: put a blank line between them",
                ));
            }
        }
        out
    }
}

/// `list-in-paragraph`.
pub(crate) struct ListInParagraph;

/// Whether `line` starts with a list marker and a space.
fn list_marker(line: &str) -> bool {
    let line = line.trim_start();
    let Some((marker, _)) = line.split_once(' ') else {
        return false;
    };
    let numbered = |m: &str| {
        !m.is_empty()
            && (m.chars().all(|c| c.is_ascii_digit())
                || m == "#"
                || (m.len() == 1 && m.chars().all(|c| c.is_ascii_alphabetic())))
    };
    matches!(marker, "-" | "*" | "+")
        || marker.strip_suffix('.').is_some_and(numbered)
        || marker
            .strip_suffix(')')
            .is_some_and(|m| numbered(m.strip_prefix('(').unwrap_or(m)))
}

impl Rule for ListInParagraph {
    fn name(&self) -> &'static str {
        "list-in-paragraph"
    }
    fn default_severity(&self) -> Severity {
        Severity::Warning
    }
    fn check(&self, cx: &Context<'_>) -> Vec<Finding> {
        let mut out = Vec::new();
        for para in cx.doc.descendants().filter(|e| e.kind == Kind::Paragraph) {
            let Some(span) = para.span else { continue };
            let Some(text) = cx.source.get(span.start..span.end) else {
                continue;
            };
            let mut offset = span.start;
            for (i, line) in text.split_inclusive('\n').enumerate() {
                if i > 0 && list_marker(line) {
                    let mut f = insert_blank(
                        self.name(),
                        cx.source,
                        offset,
                        "this line reads as part of the paragraph: if it starts a list, put a blank line before it",
                    );
                    // Offered only: the line may be prose that starts with a dash.
                    for fix in &mut f.fixes {
                        fix.safe = false;
                    }
                    out.push(f);
                    break;
                }
                offset += line.len();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::rules::hygiene::tests::fixed;

    #[test]
    fn blank_line_after_title() {
        assert_eq!(
            fixed("Title\n=====\nText.\n", "blank-line-around-block"),
            (1, "Title\n=====\n\nText.\n".to_owned())
        );
        assert_eq!(
            fixed("Title\n=====\n\nText.\n", "blank-line-around-block").0,
            0
        );
        assert_eq!(
            fixed("Para.\n.. note:: x\n", "blank-line-around-block").0,
            0
        );
        assert_eq!(fixed("- a\n- b\n", "blank-line-around-block").0, 0);
    }

    #[test]
    fn blank_line_after_directive_header() {
        assert_eq!(
            fixed(".. note::\n   Body.\n", "blank-line-after-directive-header"),
            (1, ".. note::\n\n   Body.\n".to_owned())
        );
        assert_eq!(
            fixed(".. note:: Body.\n", "blank-line-after-directive-header").0,
            0
        );
        assert_eq!(
            fixed(
                ".. image:: a.png\n   :alt: x\n",
                "blank-line-after-directive-header"
            )
            .0,
            0
        );
        assert_eq!(
            fixed(
                ".. contents::\n   :local:\n",
                "blank-line-after-directive-header"
            )
            .0,
            0
        );
    }

    #[test]
    fn tables_start_at_their_top_border() {
        let table = "Text.\n\n=====  ======\nInput  Output\n=====  ======\nrst    html\n=====  ======\n\nMore.\n";
        assert_eq!(fixed(table, "blank-line-around-block").0, 0);
        let grid = "Text.\n\n+---+\n| a |\n+---+\n\nMore.\n";
        assert_eq!(fixed(grid, "blank-line-around-block").0, 0);
    }

    /// Lines right after a header are the directive's argument when it
    /// takes one (docutils), not content: no blank line belongs there.
    #[test]
    fn directive_arguments_on_the_next_lines() {
        let rule = "blank-line-after-directive-header";
        assert_eq!(fixed(".. code::\n   python\n\n   print(1)\n", rule).0, 0);
        let text = ".. index::\n   single: plugins; sphinx-addons\n\nText.\n";
        let doc = lsdocs_rst::Parser::new()
            .keep_unknown_directives(true)
            .parse(text);
        let found: Vec<_> = crate::lint(text, &doc, &crate::Config::default())
            .into_iter()
            .filter(|f| f.rule == rule)
            .collect();
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(fixed(".. note::\n   Body\n", rule).0, 1);
    }

    #[test]
    fn literal_blocks_keep_their_lines() {
        assert_eq!(
            fixed(
                "Example::\n\n   .. note::\n      Body\n",
                "blank-line-after-directive-header"
            )
            .0,
            0
        );
    }

    #[test]
    fn list_in_paragraph() {
        // Offered only: the line may be prose.
        assert_eq!(
            fixed("Steps:\n- one\n- two\n", "list-in-paragraph"),
            (1, "Steps:\n- one\n- two\n".to_owned())
        );
        assert_eq!(fixed("Steps:\n\n- one\n", "list-in-paragraph").0, 0);
        assert_eq!(
            fixed("A sentence ending in\n- a dash.\n", "list-in-paragraph").0,
            1
        );
        assert_eq!(fixed("Steps:\n1. one\n", "list-in-paragraph").0, 1);
    }
}
