//! `include :parser:`: files in another markup, parsed by the host's
//! parser for it (`host/parse`, a block fragment) and put in place of the
//! `include` directive, as docutils inserts the children of the separate
//! document it parses such a file into.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};

use lsdocs_plugin_sdk::doctree::{Custom, Node, Span};
use lsdocs_plugin_sdk::fragment::{nest_sections, pin_spans};
use lsdocs_plugin_sdk::protocol::{
    Diagnostic, Fragment, FragmentContext, HostParseParams, Origin, ParseParams, Severity,
};
use lsdocs_plugin_sdk::{BoxFuture, Context};

/// The kind of the custom node `include :parser:` makes until it is
/// filled.
pub(crate) const INCLUDE: &str = "include";

/// The file extension whose parser stands for a docutils parser name:
/// docutils' names for its reStructuredText and Markdown parsers, else the
/// name itself (`md`, `txt`, ...).
pub(crate) fn extension(parser: &str) -> String {
    match parser.to_lowercase().as_str() {
        "restructuredtext" | "rst" | "rest" | "restx" | "rtxt" | "rstx" => "rst".into(),
        "markdown" | "md" | "commonmark" | "recommonmark" | "myst" => "md".into(),
        other => other.to_owned(),
    }
}

/// The files being included through the host, by the page they are
/// parsed for: a file asked for again while it is being parsed for the
/// same page is an inclusion cycle. Every request of a chain (here, or
/// through another parser's own handoff, such as MyST's `eval-rst`)
/// names the page as its `source`.
#[derive(Debug, Default, Clone)]
pub(crate) struct InFlight(Arc<Mutex<HashSet<(String, String)>>>);

impl InFlight {
    /// Marks `file` as being included for `page`; `None` if it already is.
    fn enter(&self, page: &str, file: &str) -> Option<Entered> {
        let key = (page.to_owned(), file.to_owned());
        let mut set = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        set.insert(key.clone()).then(|| Entered {
            set: self.clone(),
            key,
        })
    }
}

/// Unmarks its file when dropped.
struct Entered {
    set: InFlight,
    key: (String, String),
}

impl Drop for Entered {
    fn drop(&mut self) {
        self.set
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
    }
}

/// Fills `include` placeholders through `host/parse`.
pub(crate) struct Fill<'a> {
    pub(crate) params: &'a ParseParams,
    pub(crate) ctx: &'a Context,
    pub(crate) in_flight: &'a InFlight,
    pub(crate) diagnostics: &'a mut Vec<Diagnostic>,
    pub(crate) dependencies: &'a mut Vec<String>,
}

impl Fill<'_> {
    /// Replaces each placeholder in `nodes` (at any depth) with the nodes
    /// its file makes.
    pub(crate) fn fill<'b>(
        &'b mut self,
        nodes: &'b mut Vec<Node>,
        enclosing: u8,
    ) -> BoxFuture<'b, ()> {
        Box::pin(async move {
            let mut i = 0;
            while i < nodes.len() {
                if let Node::Custom(custom) = &nodes[i]
                    && custom.kind == INCLUDE
                    && custom.attrs.contains_key("parser")
                {
                    if let Some(mut parsed) = self.parse(custom).await {
                        nest_sections(&mut parsed, enclosing);
                        let n = parsed.len();
                        nodes.splice(i..=i, parsed);
                        i += n;
                        continue;
                    }
                } else {
                    // Inside a section, its title is the enclosing one.
                    let inner = match &nodes[i] {
                        Node::Section(s) => match s.children.first() {
                            Some(Node::Heading(h)) => h.level,
                            _ => enclosing,
                        },
                        _ => enclosing,
                    };
                    if let Some(children) = nodes[i].children_mut() {
                        self.fill(children, inner).await;
                    }
                }
                i += 1;
            }
        })
    }

    /// The nodes `placeholder`'s file makes, or `None` (with a problem
    /// reported) if it cannot be parsed.
    async fn parse(&mut self, placeholder: &Custom) -> Option<Vec<Node>> {
        let get = |name: &str| placeholder.attrs.get(name).and_then(|v| v.as_str());
        let parser = get("parser").unwrap_or_default();
        let file = get("source").unwrap_or_default().to_owned();
        let clipped = get("clipped").is_some();
        let text = match placeholder.children.first() {
            Some(Node::Text(t)) => t.value.clone(),
            _ => String::new(),
        };
        let page = self.params.source.clone();
        // Included nodes have an empty span at the directive's start, as
        // reStructuredText includes do.
        let at = placeholder.span.map(|s| Span::new(s.start, s.start));
        let Some(_entered) = self.in_flight.enter(&page, &file) else {
            self.problem(
                Severity::Error,
                placeholder.span,
                format!("circular inclusion in \"include\" directive: {file}"),
            );
            return Some(Vec::new());
        };
        let request = HostParseParams {
            extension: extension(parser),
            source: page.clone(),
            text,
            fragment: Some(Fragment {
                context: FragmentContext::Block,
                ..Fragment::default()
            }),
            // Clipped text no longer starts at the file's start.
            origin: (!clipped).then(|| Origin {
                source: file.clone(),
                offset: 0,
                ..Default::default()
            }),
            ..HostParseParams::default()
        };
        match self.ctx.host_parse(request).await {
            Ok(result) => {
                let mut nodes = result.document.children;
                pin_spans(&mut nodes, at);
                for mut d in result.diagnostics {
                    if clipped && d.source.as_deref().is_none_or(|s| s == page) {
                        d.source = Some(page.clone());
                        d.span = placeholder.span;
                    }
                    self.diagnostics.push(d);
                }
                self.dependencies.extend(result.dependencies);
                Some(nodes)
            }
            Err(e) => {
                self.problem(
                    Severity::Warning,
                    placeholder.span,
                    format!(
                        "\"include\" directive: cannot parse \"{file}\" with the \"{parser}\" \
                         parser: {e}"
                    ),
                );
                None
            }
        }
    }

    fn problem(&mut self, severity: Severity, span: Option<Span>, message: String) {
        self.diagnostics.push(Diagnostic {
            severity,
            message,
            source: Some(self.params.source.clone()),
            span,
            code: Some("include".into()),
            ..Default::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_names_map_to_extensions() {
        assert_eq!(extension("restructuredtext"), "rst");
        assert_eq!(extension("Markdown"), "md");
        assert_eq!(extension("myst"), "md");
        assert_eq!(extension("txt"), "txt");
    }

    #[test]
    fn a_file_in_flight_for_a_page_cannot_be_entered_again() {
        let set = InFlight::default();
        let first = set.enter("page.rst", "a.md");
        assert!(first.is_some());
        assert!(set.enter("page.rst", "a.md").is_none());
        assert!(set.enter("other.rst", "a.md").is_some());
        drop(first);
        assert!(set.enter("page.rst", "a.md").is_some());
    }
}
