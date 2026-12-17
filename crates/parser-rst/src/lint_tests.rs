//! Linting documents with rst-linter.
#![allow(clippy::unwrap_used)]

use lsdocs_plugin_sdk::Parser as _;
use lsdocs_plugin_sdk::protocol::{
    ConfigInfo, Diagnostic, Fragment, FragmentContext, InitializeParams, ParseParams, ProjectInfo,
};

/// Parses `text` as `a.rst` in a fresh project whose root holds
/// `rst-linter.toml` with `config` (if given).
async fn parse(name: &str, text: &str, config: Option<&str>, fragment: bool) -> Vec<Diagnostic> {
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
                }),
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
