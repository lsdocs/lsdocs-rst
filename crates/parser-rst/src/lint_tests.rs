//! Linting documents with rst-linter.
#![allow(clippy::unwrap_used)]

use lsdocs_plugin_sdk::Parser as _;
use lsdocs_plugin_sdk::doctree::Span;
use lsdocs_plugin_sdk::protocol::{
    ConfigInfo, Diagnostic, Fragment, FragmentContext, InitializeParams, Origin, OriginSpan,
    ParseParams, ProjectInfo,
};

/// Parses `text` as `a.rst` in a fresh project whose root holds
/// `rst-linter.toml` with `config` (if given).
async fn parse(name: &str, text: &str, config: Option<&str>, fragment: bool) -> Vec<Diagnostic> {
    parse_with(name, text, config, fragment, None).await
}

/// [`parse`] with an origin for the text.
async fn parse_with(
    name: &str,
    text: &str,
    config: Option<&str>,
    fragment: bool,
    origin: Option<Origin>,
) -> Vec<Diagnostic> {
    let root = std::env::temp_dir().join(format!("lsdocs-rst-lint-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".config")).unwrap();
    if let Some(config) = config {
        std::fs::write(root.join("rst-linter.toml"), config).unwrap();
    }
    let params = InitializeParams {
        config: ConfigInfo {
            dir: root.join(".config").to_string_lossy().into_owned(),
            name: "rst".into(),
        },
        project: ProjectInfo {
            root: Some(root.to_string_lossy().into_owned()),
            source_dir: Some(root.to_string_lossy().into_owned()),
            ..ProjectInfo::default()
        },
        ..Default::default()
    };
    let plugin = crate::plugin();
    let setup = plugin.setup(&params).unwrap();
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    let result = crate::Rst::default()
        .parse(
            ParseParams {
                source: "a.rst".into(),
                text: text.into(),
                fragment: fragment.then_some(Fragment {
                    context: FragmentContext::Block,
                    ..Default::default()
                }),
                origin,
                ..Default::default()
            },
            &ctx,
        )
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    result.diagnostics
}

#[tokio::test]
async fn lint_findings_are_lint_diagnostics() {
    let found = parse("findings", "Text  \n", None, false).await;
    let lint: Vec<_> = found.iter().filter(|d| d.lint).collect();
    assert_eq!(lint.len(), 1, "{found:?}");
    assert_eq!(lint[0].code.as_deref(), Some("trailing-whitespace"));
    assert_eq!(lint[0].source.as_deref(), Some("a.rst"));
    assert_eq!(lint[0].fixes.len(), 1);
    assert_eq!(lint[0].fixes[0].edits.len(), 1);
}

#[tokio::test]
async fn config_turns_rules_off() {
    let found = parse(
        "config",
        "Text  \n",
        Some("[rules]\ntrailing-whitespace = false\n"),
        false,
    )
    .await;
    assert!(!found.iter().any(|d| d.lint), "{found:?}");
}

#[tokio::test]
async fn fragments_are_not_linted() {
    let found = parse("fragment", "Text  \n", None, true).await;
    assert!(!found.iter().any(|d| d.lint), "{found:?}");
}

#[tokio::test]
async fn rstcheck_roles_drop_parser_messages() {
    let text = ".. rstcheck: ignore-roles=foo\n\n:foo:`x`\n";
    let found = parse("roles", text, None, false).await;
    assert!(
        !found.iter().any(|d| d.message.contains("foo")),
        "{found:?}"
    );
    let found = parse("roles-kept", ":foo:`x`\n", None, false).await;
    assert!(found.iter().any(|d| d.message.contains("foo")), "{found:?}");
}

#[tokio::test]
async fn config_problems_are_lint_diagnostics() {
    let found = parse(
        "problems",
        "Text\n",
        Some("[rules]\nline-lenght = false\n"),
        false,
    )
    .await;
    let problem: Vec<_> = found
        .iter()
        .filter(|d| d.message.contains("line-lenght"))
        .collect();
    assert_eq!(problem.len(), 1, "{found:?}");
    assert!(problem[0].lint);
}

#[test]
fn settings_list_the_linter_configs() {
    let root = std::env::temp_dir().join(format!("lsdocs-rst-lint-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".config")).unwrap();
    std::fs::create_dir_all(root.join("docs/api")).unwrap();
    std::fs::create_dir_all(root.join(".hidden")).unwrap();
    std::fs::write(root.join("docs/api/rst-linter.toml"), "").unwrap();
    std::fs::write(root.join(".hidden/rst-linter.toml"), "").unwrap();
    std::fs::create_dir_all(root.join("target/doc")).unwrap();
    std::fs::write(root.join("target/doc/rst-linter.toml"), "").unwrap();
    std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
    std::fs::write(root.join("node_modules/x/rst-linter.toml"), "").unwrap();
    let setup = crate::plugin()
        .setup(&InitializeParams {
            config: ConfigInfo {
                dir: root.join(".config").to_string_lossy().into_owned(),
                name: "rst".into(),
            },
            ..Default::default()
        })
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let names: Vec<String> = setup
        .config_files
        .iter()
        .map(|f| f.replace('\\', "/"))
        .collect();
    assert!(
        names
            .iter()
            .any(|f| f.ends_with("/rst-linter.toml") && !f.contains("docs/api")),
        "root looked for: {names:?}"
    );
    assert!(
        names
            .iter()
            .any(|f| f.ends_with("docs/api/rst-linter.toml")),
        "{names:?}"
    );
    assert!(!names.iter().any(|f| f.contains(".hidden")), "{names:?}");
    assert!(
        !names
            .iter()
            .any(|f| f.contains("target/") || f.contains("node_modules")),
        "{names:?}"
    );
}

/// A text span and the source span it came from, as `(start, end)` pairs.
type SpanPair = ((u32, u32), (u32, u32));

/// `spans` pairs fragment text offsets with source offsets.
fn origin(source: &str, offset: u32, spans: &[SpanPair]) -> Option<Origin> {
    Some(Origin {
        source: source.into(),
        offset,
        spans: spans
            .iter()
            .map(|&((ts, te), (ss, se))| OriginSpan {
                text: Span::new(ts, te),
                source: Span::new(ss, se),
            })
            .collect(),
    })
}

#[tokio::test]
async fn fragment_with_origin_is_linted() {
    let found = parse_with(
        "frag-origin",
        "Text  \n",
        None,
        true,
        origin("page.md", 100, &[]),
    )
    .await;
    let lint: Vec<_> = found.iter().filter(|d| d.lint).collect();
    assert_eq!(lint.len(), 1, "{found:?}");
    assert_eq!(lint[0].code.as_deref(), Some("trailing-whitespace"));
    assert_eq!(lint[0].source.as_deref(), Some("page.md"));
    assert_eq!(lint[0].span.map(|s| (s.start, s.end)), Some((104, 106)));
    assert_eq!(lint[0].fixes[0].edits[0].span.start, 104);
}

#[tokio::test]
async fn fragment_with_line_map_has_no_fixes() {
    let found = parse_with(
        "frag-lines",
        "a\n\nText  \n",
        None,
        true,
        origin(
            "m.py",
            0,
            &[((0, 2), (10, 12)), ((2, 3), (30, 31)), ((3, 10), (50, 57))],
        ),
    )
    .await;
    let lint: Vec<_> = found.iter().filter(|d| d.lint).collect();
    assert_eq!(lint.len(), 1, "{found:?}");
    assert_eq!(lint[0].span.map(|s| (s.start, s.end)), Some((54, 56)));
    assert!(lint[0].fixes.is_empty());
}

#[tokio::test]
async fn fragment_skips_final_newline() {
    let found = parse_with("frag-eof", "Text", None, true, origin("page.md", 0, &[])).await;
    assert!(!found.iter().any(|d| d.lint), "{found:?}");
}

#[tokio::test]
async fn fixes_say_whether_they_are_safe() {
    let found = parse("safe", "Steps:\n- one\n- two\n\nText  \n", None, false).await;
    let safe = |code: &str| {
        found
            .iter()
            .find(|d| d.code.as_deref() == Some(code))
            .unwrap()
            .fixes[0]
            .safe
    };
    assert!(safe("trailing-whitespace"));
    assert!(!safe("list-in-paragraph"));
}

/// A problem in `rst-linter.toml` is reported with the first document
/// parsed, and again each time that document is parsed (a rebuild must
/// not lose it, and its cached result must carry it), but not with others.
#[tokio::test]
async fn config_problems_stay_with_their_document() {
    let root = std::env::temp_dir().join(format!("lsdocs-rst-lint-owner-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".config")).unwrap();
    std::fs::write(root.join("rst-linter.toml"), "nosuchkey = 1\n").unwrap();
    let params = InitializeParams {
        config: ConfigInfo {
            dir: root.join(".config").to_string_lossy().into_owned(),
            name: "rst".into(),
        },
        project: ProjectInfo {
            root: Some(root.to_string_lossy().into_owned()),
            source_dir: Some(root.to_string_lossy().into_owned()),
            ..ProjectInfo::default()
        },
        ..Default::default()
    };
    let plugin = crate::plugin();
    let setup = plugin.setup(&params).unwrap();
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    let rst = crate::Rst::default();
    let mut config_problems = Vec::new();
    for source in ["a.rst", "b.rst", "a.rst"] {
        let result = rst
            .parse(
                ParseParams {
                    source: source.into(),
                    text: "Text\n".into(),
                    ..Default::default()
                },
                &ctx,
            )
            .await
            .unwrap();
        let n = result
            .diagnostics
            .iter()
            .filter(|d| d.code.as_deref() == Some("config"))
            .count();
        config_problems.push((source, n));
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(config_problems, [("a.rst", 1), ("b.rst", 0), ("a.rst", 1)]);
}

/// A plugin's directive that takes an argument (`index` in sphinx-addons)
/// has it on the lines after its header: not content needing a blank line.
#[tokio::test]
async fn declared_directive_arguments_are_not_content() {
    let root =
        std::env::temp_dir().join(format!("lsdocs-rst-lint-declared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".config")).unwrap();
    let params = InitializeParams {
        config: ConfigInfo {
            dir: root.join(".config").to_string_lossy().into_owned(),
            name: "rst".into(),
        },
        project: ProjectInfo {
            root: Some(root.to_string_lossy().into_owned()),
            source_dir: Some(root.to_string_lossy().into_owned()),
            ..ProjectInfo::default()
        },
        ..Default::default()
    };
    let plugin = crate::plugin();
    let setup = plugin.setup(&params).unwrap();
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    let syntax = serde_json::from_value(serde_json::json!({"directives": [
        {"name": "index", "optional_arguments": 1, "final_argument_whitespace": true,
         "options": {"name": "value"}, "content": "text"},
        {"name": "aside", "content": "blocks"},
    ]}))
    .unwrap();
    let text = ".. index::\n   single: plugins; sphinx-addons\n\n.. aside::\n   Body.\n";
    let result = crate::Rst::default()
        .parse(
            ParseParams {
                source: "a.rst".into(),
                text: text.into(),
                syntax,
                ..Default::default()
            },
            &ctx,
        )
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let lines: Vec<usize> = result
        .diagnostics
        .iter()
        .filter(|d| d.code.as_deref() == Some("blank-line-after-directive-header"))
        .filter_map(|d| d.span)
        .map(|s| text[..s.start as usize].matches('\n').count() + 1)
        .collect();
    // `aside` takes no argument: its content right after the header is
    // still flagged.
    assert_eq!(lines, [5]);
}
