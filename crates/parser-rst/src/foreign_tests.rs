//! `include :parser:` through `host/parse`.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lsdocs_plugin_sdk::doctree::{Document, Node, Paragraph, Span, Text};
use lsdocs_plugin_sdk::protocol::{
    Diagnostic, FragmentContext, HostParseParams, InitializeParams, Origin, ParseParams,
    ParseResult, ProjectInfo, Severity,
};
use lsdocs_plugin_sdk::{BoxFuture, Context, Event, EventSink, Parser as _, Plugin, PluginResult};

use crate::Rst;

/// A source directory holding `files`, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir =
            std::env::temp_dir().join(format!("lsdocs-foreign-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    fn init(&self) -> InitializeParams {
        InitializeParams {
            project: ProjectInfo {
                source_dir: Some(self.0.to_string_lossy().into_owned()),
                ..ProjectInfo::default()
            },
            ..InitializeParams::default()
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Seen = Arc<Mutex<Vec<ParseParams>>>;

/// A Markdown parser that makes one paragraph of its text, with a warning
/// on the text's second byte.
struct FakeMd(Seen);

impl lsdocs_plugin_sdk::Parser for FakeMd {
    fn extensions(&self) -> Vec<String> {
        vec!["md".into()]
    }

    async fn parse(&self, params: ParseParams, _ctx: &Context) -> PluginResult<ParseResult> {
        self.0.lock().unwrap().push(params.clone());
        let mut document = Document::new(params.source.clone());
        document.children = vec![
            Paragraph {
                span: Some(Span::new(0, 3)),
                children: vec![Node::Text(Text {
                    span: Some(Span::new(0, 3)),
                    value: params.text.trim().to_owned(),
                })],
            }
            .into(),
        ];
        let result = ParseResult {
            document,
            diagnostics: vec![Diagnostic {
                severity: Severity::Warning,
                message: "from md".into(),
                source: Some(params.source.clone()),
                span: Some(Span::new(1, 2)),
                code: None,
                ..Default::default()
            }],
            dependencies: Vec::new(),
        };
        Ok(lsdocs_plugin_sdk::fragment::finish(&params, result))
    }
}

/// Parses `text` as `page.rst` in `dir`, with the stand-in Markdown parser
/// as the host's.
async fn parse(dir: &Dir, text: &str) -> (ParseResult, Seen) {
    let seen = Seen::default();
    let md = Plugin::new("fake-md", "0").parser(FakeMd(seen.clone()));
    let plugin = crate::plugin();
    let setup = plugin.setup(&dir.init()).unwrap();
    let ctx = lsdocs_plugin_sdk::testing::context_with_parsers(&plugin, &setup, vec![md]);
    let request = ParseParams {
        source: "page.rst".into(),
        text: text.into(),
        ..ParseParams::default()
    };
    (Rst::default().parse(request, &ctx).await.unwrap(), seen)
}

fn paragraphs(nodes: &[Node]) -> Vec<(&Paragraph, String)> {
    nodes
        .iter()
        .filter_map(|n| match n {
            Node::Paragraph(p) => Some((p, lsdocs_plugin_sdk::doctree::plain_text(&p.children))),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn markdown_files_are_parsed_by_the_host_in_place() {
    let dir = Dir::new("md", &[("part.md", "Part.\n")]);
    let text = "Before.\n\n.. include:: part.md\n   :parser: markdown\n\nAfter.\n";
    let (result, seen) = parse(&dir, text).await;

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].text, "Part.\n");
    assert_eq!(seen[0].source, "page.rst");
    assert_eq!(
        seen[0].fragment.as_ref().unwrap().context,
        FragmentContext::Block
    );
    assert_eq!(
        seen[0].origin,
        Some(Origin {
            source: "part.md".into(),
            offset: 0,
            ..Default::default()
        })
    );

    let found = paragraphs(&result.document.children);
    let texts: Vec<&str> = found.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(texts, ["Before.", "Part.", "After."]);
    let at = u32::try_from(text.find(".. include").unwrap()).unwrap();
    assert_eq!(found[1].0.span, Some(Span::new(at, at)));
    // The Markdown parser's diagnostic is in the included file.
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(result.diagnostics[0].source.as_deref(), Some("part.md"));
    assert_eq!(result.diagnostics[0].span, Some(Span::new(1, 2)));
    assert!(
        result.dependencies.iter().any(|d| d.ends_with("/part.md")),
        "{:?}",
        result.dependencies
    );
}

#[tokio::test]
async fn clipped_files_report_at_the_directive() {
    let dir = Dir::new("clip", &[("part.md", "Skip.\ncut\nKept.\n")]);
    let text = ".. include:: part.md\n   :parser: md\n   :start-after: cut\n";
    let (result, seen) = parse(&dir, text).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].text, "\nKept.\n");
    assert_eq!(seen[0].origin, None);
    assert_eq!(result.diagnostics[0].source.as_deref(), Some("page.rst"));
    // The directive, without its last newline.
    let end = u32::try_from(text.len() - 1).unwrap();
    assert_eq!(result.diagnostics[0].span, Some(Span::new(0, end)));
}

#[tokio::test]
async fn without_a_parser_for_it_the_placeholder_stays() {
    let dir = Dir::new("none", &[("part.txt", "Text.\n")]);
    let text = ".. include:: part.txt\n   :parser: txt\n";
    let (result, _) = parse(&dir, text).await;
    let Node::Custom(custom) = &result.document.children[0] else {
        panic!("{:?}", result.document.children)
    };
    assert_eq!(custom.kind, "include");
    assert_eq!(custom.attrs["parser"], "txt");
    assert!(
        result.diagnostics[0].message.starts_with(
            "\"include\" directive: cannot parse \"part.txt\" with the \"txt\" parser"
        ),
        "{:?}",
        result.diagnostics
    );
}

/// A host whose only parser is `rst`, which may ask it again.
#[derive(Clone)]
struct Loop {
    rst: Rst,
    setup: lsdocs_plugin_sdk::Setup,
}

impl EventSink for Loop {
    fn send(&self, _event: Event) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }

    fn parse(&self, params: HostParseParams) -> BoxFuture<'_, Result<ParseResult, String>> {
        Box::pin(async move {
            let ctx = Context::new(Arc::new(self.clone()), &self.setup);
            let request = ParseParams {
                source: params.source,
                text: params.text,
                fragment: params.fragment,
                origin: params.origin,
                ..ParseParams::default()
            };
            self.rst
                .parse(request, &ctx)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

#[tokio::test]
async fn inclusion_cycles_through_the_host_end() {
    let dir = Dir::new(
        "cycle",
        &[
            ("a.rst", "Alpha.\n\n.. include:: b.rst\n   :parser: rst\n"),
            ("b.rst", "Beta.\n\n.. include:: a.rst\n   :parser: rst\n"),
        ],
    );
    let plugin = crate::plugin();
    let setup = plugin.setup(&dir.init()).unwrap();
    let rst = Rst::default();
    let ctx = Context::new(
        Arc::new(Loop {
            rst: rst.clone(),
            setup: setup.clone(),
        }),
        &setup,
    );
    let request = ParseParams {
        source: "a.rst".into(),
        text: std::fs::read_to_string(dir.0.join("a.rst")).unwrap(),
        ..ParseParams::default()
    };
    let result = rst.parse(request, &ctx).await.unwrap();
    let texts: Vec<String> = paragraphs(&result.document.children)
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    // a.rst, then b.rst, then a.rst once more, whose include of b.rst is
    // the cycle.
    assert_eq!(texts, ["Alpha.", "Beta.", "Alpha."]);
    let cycles: Vec<&Diagnostic> = result
        .diagnostics
        .iter()
        .filter(|d| d.message.starts_with("circular inclusion"))
        .collect();
    assert_eq!(cycles.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(
        cycles[0].message,
        "circular inclusion in \"include\" directive: b.rst"
    );
}
