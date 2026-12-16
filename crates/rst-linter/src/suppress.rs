//! Suppression comments: `.. rst-linter: ...` and rstcheck's.

use lsdocs_rst::nodes::{Element, Kind};

use crate::Span;

/// Which rules a document's comments turn off, and where.
///
/// `.. rst-linter: disable=a,b` turns rules off for the next block,
/// `disable-file=a,b` for the whole file; without `=` they cover every
/// rule. rstcheck's `ignore-next-code-block` turns every rule off for
/// the next block; its other comments only fill the lists below, which
/// callers use to drop matching parser messages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Suppressions {
    /// Regions with the rules turned off there (`None`: all of them).
    regions: Vec<(Span, Option<Vec<String>>)>,
    /// rstcheck `ignore-directives`.
    pub ignored_directives: Vec<String>,
    /// rstcheck `ignore-roles`.
    pub ignored_roles: Vec<String>,
    /// rstcheck `ignore-substitutions`.
    pub ignored_substitutions: Vec<String>,
}

/// A comma-separated list.
fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `span` widened to whole lines of `source`.
fn whole_lines(source: &str, span: Span) -> Span {
    let start = source
        .get(..span.start)
        .and_then(|s| s.rfind('\n'))
        .map_or(0, |i| i + 1);
    let end = source
        .get(span.end..)
        .and_then(|s| s.find('\n'))
        .map_or(source.len(), |i| span.end + i + 1);
    Span { start, end }
}

impl Suppressions {
    /// Reads the suppression comments of a document.
    pub fn read(source: &str, doc: &Element) -> Suppressions {
        let mut out = Suppressions::default();
        let whole = Span {
            start: 0,
            end: source.len(),
        };
        for parent in std::iter::once(doc).chain(doc.descendants()) {
            let children: Vec<&Element> = parent.elements().collect();
            for (i, comment) in children.iter().enumerate() {
                if comment.kind != Kind::Comment {
                    continue;
                }
                let text = comment.astext();
                let text = text.trim();
                let next = || {
                    children[i + 1..]
                        .iter()
                        .find(|e| !matches!(e.kind, Kind::SystemMessage | Kind::Comment))
                        .and_then(|e| e.span)
                        .map(|s| whole_lines(source, s))
                };
                if let Some(rest) = text.strip_prefix("rst-linter:") {
                    let rest = rest.trim();
                    let (what, rules) = match rest.split_once('=') {
                        Some((what, rules)) => (what.trim(), Some(list(rules))),
                        None => (rest, None),
                    };
                    match what {
                        "disable" => {
                            if let Some(span) = next() {
                                out.regions.push((span, rules));
                            }
                        }
                        "disable-file" => out.regions.push((whole, rules)),
                        _ => {}
                    }
                } else if let Some(rest) = text.strip_prefix("rstcheck:") {
                    let rest = rest.trim();
                    let (what, value) = rest.split_once('=').unwrap_or((rest, ""));
                    match what.trim() {
                        "ignore-next-code-block" => {
                            if let Some(span) = next() {
                                out.regions.push((span, None));
                            }
                        }
                        "ignore-directives" => out.ignored_directives.extend(list(value)),
                        "ignore-roles" => out.ignored_roles.extend(list(value)),
                        "ignore-substitutions" => out.ignored_substitutions.extend(list(value)),
                        _ => {}
                    }
                }
            }
        }
        out
    }

    /// Whether a finding of `rule` at `span` survives the comments.
    pub fn allows(&self, rule: &str, span: Span) -> bool {
        !self.regions.iter().any(|(region, rules)| {
            region.start <= span.start
                && span.start < region.end.max(region.start + 1)
                && rules
                    .as_ref()
                    .is_none_or(|rules| rules.iter().any(|r| r == rule))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, lint};

    fn rules(text: &str) -> Vec<&'static str> {
        let doc = lsdocs_rst::parse(text);
        lint(text, &doc, &Config::default())
            .into_iter()
            .map(|f| f.rule)
            .collect()
    }

    #[test]
    fn disable_next_block() {
        let text = ".. rst-linter: disable=trailing-whitespace\n\nText  \n\nMore  \n";
        let doc = lsdocs_rst::parse(text);
        let left: Vec<_> = lint(text, &doc, &Config::default())
            .into_iter()
            .filter(|f| f.rule == "trailing-whitespace")
            .map(|f| f.span.start)
            .collect();
        assert_eq!(left, [text.find("More").unwrap_or(0) + 4]);
    }

    #[test]
    fn disable_file() {
        let text = ".. rst-linter: disable-file=trailing-whitespace\n\nA  \n\nB  \n";
        assert!(!rules(text).contains(&"trailing-whitespace"));
    }

    #[test]
    fn bare_disable_all() {
        assert_eq!(
            rules(".. rst-linter: disable\n\nTitle\n=========\nText  \n"),
            Vec::<&str>::new()
        );
        assert!(rules(".. rst-linter: disable-file\n\nA  \n\nB  \n").is_empty());
    }

    #[test]
    fn rstcheck_next_code_block() {
        let text = ".. rstcheck: ignore-next-code-block\n\n.. code:: python\n\n   x = 1  \n";
        assert!(!rules(text).contains(&"trailing-whitespace"));
    }

    #[test]
    fn rstcheck_lists() {
        let text = ".. rstcheck: ignore-directives=foo,bar\n.. rstcheck: ignore-roles=baz\n.. rstcheck: ignore-substitutions=s\n.. rstcheck: ignore-languages=python\n";
        let sup = Suppressions::read(text, &lsdocs_rst::parse(text));
        assert_eq!(sup.ignored_directives, ["foo", "bar"]);
        assert_eq!(sup.ignored_roles, ["baz"]);
        assert_eq!(sup.ignored_substitutions, ["s"]);
    }
}
