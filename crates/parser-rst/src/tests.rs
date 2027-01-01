#![allow(clippy::unwrap_used, clippy::panic)]
use lsdocs_plugin_sdk::doctree::{Document, Node, plain_text};
use lsdocs_plugin_sdk::protocol::{Diagnostic, OptionSyntax, Severity, Syntax};
use serde_json::json;

use super::parse;

fn doc(text: &str) -> (Document, Vec<Diagnostic>) {
    parse("guide/page.rst", text, None, &Syntax::default())
}

fn with_syntax(text: &str, syntax: serde_json::Value) -> (Document, Vec<Diagnostic>) {
    let syntax: Syntax = serde_json::from_value(syntax).unwrap();
    parse("guide/page.rst", text, None, &syntax)
}

fn kinds(doc: &Document) -> Vec<String> {
    doc.descendants().map(|n| n.kind().into_owned()).collect()
}

#[test]
fn sections_nest_and_titles_stay_sections() {
    let (d, diagnostics) = doc("Title\n=====\n\nIntro.\n\nPart\n----\n\nText.\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Node::Section(top) = &d.children[0] else {
        panic!("{d:?}")
    };
    assert_eq!(top.id, None);
    let Node::Heading(h) = &top.children[0] else {
        panic!()
    };
    assert_eq!((h.level, plain_text(&h.children)), (1, "Title".into()));
    let Some(Node::Section(part)) = top.children.last() else {
        panic!()
    };
    let Node::Heading(h) = &part.children[0] else {
        panic!()
    };
    assert_eq!(h.level, 2);
    assert_eq!(d.title().as_deref(), Some("Title"));
}

#[test]
fn labels_become_ids_and_references_links() {
    let (d, diagnostics) = doc(
        ".. _My Label:\n\nTitle\n=====\n\nSee `Other`_, `Title`_ and `My Label`_.\n\n\
         Other\n-----\n\nUnreferenced\n------------\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let ids: Vec<_> = d
        .descendants()
        .filter_map(|n| match n {
            Node::Section(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    // The label; the referenced title's own id; none for the rest.
    assert_eq!(ids, [Some("my-label".into()), Some("other".into()), None]);
    let links: Vec<_> = d
        .descendants()
        .filter_map(|n| match n {
            Node::Link(l) => Some(json!([l.url, l.target, plain_text(&l.children)])),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        [
            json!(["#other", {"anchor": "other"}, "Other"]),
            json!(["#title", {"anchor": "title"}, "Title"]),
            json!(["#my-label", {"anchor": "my-label"}, "My Label"]),
        ]
    );
}

#[test]
fn declared_directives_and_roles_become_syntax_nodes() {
    let syntax = json!({
        "directives": [
            {"name": "versionadded", "required_arguments": 1, "final_argument_whitespace": true,
             "options": {"class": "value", "hidden": "flag"}, "content": "blocks"},
            {"name": "centered", "required_arguments": 1, "final_argument_whitespace": true,
             "argument": "inline"},
            {"name": "code-block", "optional_arguments": 1, "content": "text"},
        ],
        "roles": [{"name": "kbd"}],
    });
    let (d, diagnostics) = with_syntax(
        ".. versionadded:: 1.2 beta\n   :class: x\n   :hidden:\n\n   *New* here.\n\n\
         .. centered:: Hello *world*\n\n\
         .. code-block:: rust\n\n   fn main() {}\n   // done\n\n\
         Press :kbd:`Ctrl\\+C`.\n",
        syntax.clone(),
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let value = serde_json::to_value(&d.children).unwrap();
    assert_eq!(value[0]["type"], "directive");
    assert_eq!(value[0]["name"], "versionadded");
    assert_eq!(value[0]["argument"], "1.2 beta");
    assert_eq!(value[0]["options"], json!({"class": "x", "hidden": true}));
    assert_eq!(value[0]["children"][0]["type"], "paragraph");
    assert_eq!(value[0]["children"][0]["children"][0]["type"], "emphasis");
    assert_eq!(value[1]["name"], "centered");
    assert_eq!(value[1]["children"][0]["kind"], "directive_argument");
    assert_eq!(value[1]["children"][0]["children"][1]["type"], "emphasis");
    assert_eq!(
        (&value[2]["argument"], &value[2]["content"]),
        (&json!("rust"), &json!("fn main() {}\n// done"))
    );
    let role = &value[3]["children"][1];
    assert_eq!(role["type"], "role");
    assert_eq!(
        (&role["name"], &role["text"]),
        (&json!("kbd"), &json!("Ctrl+C"))
    );
    assert_eq!(role["children"][0]["value"], "Ctrl+C");
    // Declarations are checked as docutils checks directives.
    let (_, diagnostics) = with_syntax(".. versionadded::\n   :nope: 1\n", syntax);
    assert!(
        diagnostics[0]
            .message
            .contains("Error in \"versionadded\" directive"),
        "{diagnostics:?}"
    );
    // Undeclared, the role is unknown.
    let (_, diagnostics) = doc(":kbd:`x`\n");
    assert!(
        diagnostics[0]
            .message
            .contains("Unknown interpreted text role \"kbd\""),
        "{diagnostics:?}"
    );
}

#[test]
fn declared_domain_patterns_name_the_role_as_written() {
    let syntax = json!({"roles": [{"name": "py:*"}]});
    let (d, diagnostics) = with_syntax(
        ":py:func:`os.path.join` and :Py:Class:`A`
",
        syntax,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let value = serde_json::to_value(&d.children).unwrap();
    let para = &value[0]["children"];
    assert_eq!(para[0]["type"], "role");
    assert_eq!(
        (&para[0]["name"], &para[0]["text"]),
        (&json!("py:func"), &json!("os.path.join"))
    );
    assert_eq!(
        (&para[2]["name"], &para[2]["text"]),
        (&json!("py:class"), &json!("A"))
    );
}

#[test]
fn bibliographic_fields_are_metadata() {
    let (d, _) =
        doc(":Author: Me\n:Authors: A; B\n:Version: 1.0\n:Title: Custom title\n\nTitle\n=====\n");
    assert_eq!(d.metadata["author"], json!("Me"));
    assert_eq!(d.metadata["authors"], json!(["A", "B"]));
    assert_eq!(d.metadata["version"], json!("1.0"));
    assert_eq!(d.title().as_deref(), Some("Custom title"));
    assert_eq!(kinds(&d)[0], "section");
    // Other fields: booleans and numbers as such.
    let (d, _) = doc(":nav_order: 3\n:nav_exclude: true\n:weight: 0.5\n:tag: v2\n\nText.\n");
    assert_eq!(
        json!(d.metadata),
        json!({"nav_order": 3, "nav_exclude": true, "weight": 0.5, "tag": "v2"})
    );
}

#[test]
fn common_constructs_have_core_kinds() {
    let (d, diagnostics) = doc(".. note:: Careful.\n\n\
         .. admonition:: Mine\n\n   Text.\n\n\
         Term\n   Definition.\n\n\
         Footnote [#]_ and :math:`x^2`.\n\n\
         .. [#] The note.\n\n\
         .. math:: E = mc^2\n\n\
         .. figure:: pic.png\n   :alt: A picture\n   :name: fig\n\n   The caption.\n\n\
         .. code:: rust\n\n   fn main() {}\n\n\
         ----\n\n\
         | line one\n| line two\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let k = kinds(&d);
    for kind in [
        "admonition",
        "definition_list",
        "definition_term",
        "footnote_reference",
        "footnote_definition",
        "math",
        "figure",
        "image",
        "caption",
        "code_block",
        "thematic_break",
        "line_break",
    ] {
        assert!(k.iter().any(|x| x == kind), "no {kind} in {k:?}");
    }
    let admonitions: Vec<_> = d
        .descendants()
        .filter_map(|n| match n {
            Node::Admonition(a) => Some((a.kind.clone(), a.title.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        admonitions,
        [
            ("note".into(), None),
            ("admonition".into(), Some("Mine".into()))
        ]
    );
    let figure = d
        .descendants()
        .find_map(|n| match n {
            Node::Figure(f) => Some(f),
            _ => None,
        })
        .unwrap();
    assert_eq!(figure.id.as_deref(), Some("fig"));
    let code = d
        .descendants()
        .find_map(|n| match n {
            Node::CodeBlock(c) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (code.language.as_deref(), code.value.as_str()),
        (Some("rust"), "fn main() {}")
    );
}

#[test]
fn unknown_directives_become_directive_nodes() {
    let (d, diagnostics) = doc(".. mermaid:: arg\n   :theme: dark\n\n   graph TD; A-->B\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Node::Directive(c) = &d.children[0] else {
        panic!("{d:?}")
    };
    assert_eq!(c.name, "mermaid");
    assert_eq!(c.argument.as_deref(), Some("arg"));
    assert_eq!(json!(c.options), json!({"theme": "dark"}));
    assert_eq!(c.content.as_deref(), Some("graph TD; A-->B"));
}

#[test]
fn builtins_list_the_standard_directives() {
    let b = crate::builtins();
    let directives: Vec<&str> = b.directives.iter().map(|d| d.name.as_str()).collect();
    for name in ["note", "code-block", "figure", "include", "table"] {
        assert!(directives.contains(&name), "{name}: {directives:?}");
    }
    let roles: Vec<&str> = b.roles.iter().map(|r| r.name.as_str()).collect();
    for name in ["sub", "sup", "code"] {
        assert!(roles.contains(&name), "{name}: {roles:?}");
    }
    assert!(
        !roles.contains(&"target"),
        "unimplemented roles are not built in"
    );
    let figure = b.directives.iter().find(|d| d.name == "figure").unwrap();
    assert_eq!(figure.required_arguments, 1);
    assert!(figure.options.contains_key("width"), "{figure:?}");
    // Every built-in name is one the standard set parses.
    for name in &directives {
        assert!(lsdocs_rst::standard_spec(name).is_some(), "{name}");
    }
}

/// The one admonition of a page.
fn admonition(text: &str) -> lsdocs_plugin_sdk::doctree::Admonition {
    let (d, diagnostics) = doc(text);
    assert!(diagnostics.is_empty(), "{text}: {diagnostics:?}");
    d.descendants()
        .find_map(|n| match n {
            Node::Admonition(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn collapsible_admonitions() {
    use lsdocs_plugin_sdk::doctree::Collapsible;
    for (option, expected) in [
        ("   :collapsible: open\n", Some(Collapsible::Open)),
        ("   :collapsible:  OPEN \n", Some(Collapsible::Open)),
        ("   :collapsible: closed\n", Some(Collapsible::Closed)),
        ("   :collapsible: false\n", Some(Collapsible::Closed)),
        ("   :collapsible:\n", Some(Collapsible::Closed)),
        ("   :class: x\n", None),
    ] {
        for directive in ["note::", "admonition:: Mine"] {
            let a = admonition(&format!(".. {directive}\n{option}\n   Text.\n"));
            assert_eq!(a.collapsible, expected, "{directive} {option:?}");
        }
    }
}

#[test]
fn an_admonitions_class_is_its_kind() {
    for (directive, kind) in [
        ("admonition:: Mine\n   :class: tip extra", "tip"),
        ("admonition:: Mine\n   :class: Reading_List", "reading-list"),
        ("admonition:: Mine", "admonition"),
        ("admonition:: Tip", "admonition"),
        ("admonition:: Use :code:`x` *now*", "admonition"),
        ("admonition:: E :math:`a^2` x", "admonition"),
        ("admonition:: `text <http://a.b>`_ now", "admonition"),
        (r"admonition:: a\*b\ c", "admonition"),
        // The class of a directive's own kind changes nothing.
        ("note::\n   :class: tip", "note"),
    ] {
        let a = admonition(&format!(".. {directive}\n\n   Text.\n"));
        assert_eq!(a.kind, kind, "{directive}");
    }
    // A class from the `class` directive is a written one too.
    let a = admonition(".. class:: tip\n\n.. admonition:: Mine\n\n   Text.\n");
    assert_eq!(a.kind, "tip");
    let a = admonition(".. class:: tip\n\n.. admonition:: Use :code:`x`\n\n   Text.\n");
    assert_eq!(a.kind, "tip");
}

#[test]
fn builtin_admonitions_fold() {
    let b = crate::builtins();
    for name in [
        "attention",
        "caution",
        "danger",
        "error",
        "hint",
        "important",
        "note",
        "tip",
        "warning",
        "admonition",
    ] {
        let d = b.directives.iter().find(|d| d.name == name).unwrap();
        let option = &d.options["collapsible"];
        assert_eq!(option.kind, OptionSyntax::Value, "{name}");
    }
    let topic = b.directives.iter().find(|d| d.name == "topic").unwrap();
    assert!(!topic.options.contains_key("collapsible"));
}

#[test]
fn builtins_have_descriptions() {
    let b = crate::builtins();
    let described = |d: &Option<String>| d.as_deref().is_some_and(|d| !d.trim().is_empty());
    let mut missing = Vec::new();
    for d in &b.directives {
        if !described(&d.description) {
            missing.push(format!("directive {}", d.name));
        }
        for (option, spec) in &d.options {
            if !described(&spec.description) {
                missing.push(format!("option {}:{option}", d.name));
            }
        }
    }
    for r in &b.roles {
        if !described(&r.description) {
            missing.push(format!("role {}", r.name));
        }
    }
    assert!(
        missing.is_empty(),
        "no description:\n{}",
        missing.join("\n")
    );
}

#[test]
fn problems_are_diagnostics_with_spans() {
    let text = "Para with `broken link.\n\nAnd unknown_.\n";
    let (_, diagnostics) = doc(text);
    let found: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            let s = d.span.unwrap();
            (
                d.severity,
                d.message.clone(),
                &text[s.start as usize..s.end as usize],
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                Severity::Warning,
                "Inline interpreted text or phrase reference start-string without end-string."
                    .to_owned(),
                "`"
            ),
            (
                Severity::Warning,
                "Unknown target name: \"unknown\".".to_owned(),
                "unknown_"
            ),
        ]
    );
    assert!(
        diagnostics
            .iter()
            .all(|d| d.source.as_deref() == Some("guide/page.rst"))
    );
}

#[test]
fn includes_read_from_the_source_directory() {
    let dir = std::env::temp_dir().join(format!("lsdocs-parser-rst-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("guide")).unwrap();
    std::fs::write(dir.join("guide/part.txt"), "Included *text*.\n").unwrap();
    let (d, diagnostics) = parse(
        "guide/page.rst",
        ".. include:: part.txt\n",
        Some(dir.to_str().unwrap()),
        &Syntax::default(),
    );
    std::fs::remove_dir_all(&dir).ok();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(plain_text(&d.children), "Included text.");
    // Without file access the directive is reported.
    let (_, diagnostics) = doc(".. include:: part.txt\n");
    assert_eq!(diagnostics[0].message, "\"include\" directive disabled.");
}

#[tokio::test]
async fn docutils_conf_settings_apply() {
    use lsdocs_plugin_sdk::Parser as _;
    let dir = std::env::temp_dir().join(format!("lsdocs-rst-conf-{}", std::process::id()));
    let conf = dir.join("lsdocs/rst/docutils.conf");
    std::fs::create_dir_all(conf.parent().unwrap()).unwrap();
    std::fs::write(
        &conf,
        "[general]\nsmart_quotes: yes\n[restructuredtext parser]\npep_references: yes\n",
    )
    .unwrap();
    let params = lsdocs_plugin_sdk::protocol::InitializeParams {
        config: lsdocs_plugin_sdk::protocol::ConfigInfo {
            dir: dir.to_string_lossy().into_owned(),
            name: "rst".into(),
        },
        ..Default::default()
    };
    let plugin = crate::plugin();
    let setup = plugin.setup(&params).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(setup.config_files, ["lsdocs/rst/docutils.conf"]);
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    let result = crate::Rst::default()
        .parse(
            lsdocs_plugin_sdk::protocol::ParseParams {
                source: "a.rst".into(),
                text: "See PEP 8.\n".into(),
                syntax: Default::default(),
                ..Default::default()
            },
            &ctx,
        )
        .await
        .unwrap();
    let json = serde_json::to_string(&result.document).unwrap();
    assert!(json.contains("pep-0008"), "{json}");
}

#[test]
fn task_list_items_are_checked_or_not() {
    let (doc, diagnostics) =
        doc("- [ ] todo\n- [x] done\n- [X] also done\n- plain\n- [y] not a box\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Node::List(list) = &doc.children[0] else {
        panic!("{:?}", doc.children)
    };
    let items: Vec<_> = list
        .children
        .iter()
        .map(|n| match n {
            Node::ListItem(i) => (i.checked, plain_text(&i.children)),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        items,
        [
            (Some(false), "todo".to_owned()),
            (Some(true), "done".to_owned()),
            (Some(true), "also done".to_owned()),
            (None, "plain".to_owned()),
            (None, "[y] not a box".to_owned()),
        ]
    );
}

#[test]
fn diagnostics_about_included_files_have_spans_there() {
    let dir = std::env::temp_dir().join(format!("lsdocs-rst-include-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("guide/sub")).unwrap();
    let part = "First paragraph, long enough.\n\nBad *emphasis here.\n\n`unclosed\n";
    std::fs::write(dir.join("guide/sub/part.txt"), part).unwrap();
    let (_, diagnostics) = parse(
        "guide/page.rst",
        "Title\n=====\n\nIntro *also bad.\n\n.. include:: sub/part.txt\n",
        Some(dir.to_str().unwrap()),
        &Syntax::default(),
    );
    std::fs::remove_dir_all(&dir).ok();
    let found: Vec<_> = diagnostics
        .iter()
        .map(|d| {
            let span = d.span.unwrap_or_else(|| panic!("no span: {d:?}"));
            let file = d.source.as_deref().unwrap();
            let text = if file == "guide/page.rst" {
                "Title\n=====\n\nIntro *also bad.\n\n.. include:: sub/part.txt\n"
            } else {
                assert_eq!(file, "guide/sub/part.txt");
                part
            };
            (file, &text[span.start as usize..span.end as usize])
        })
        .collect();
    assert_eq!(
        found,
        [
            ("guide/page.rst", "*"),
            ("guide/sub/part.txt", "Bad *emphasis here."),
            ("guide/sub/part.txt", "`unclosed"),
        ],
        "{diagnostics:#?}"
    );
}

/// Parses `text` with the plugin as a fragment of `page.md`, from `origin`.
async fn fragment(
    text: &str,
    context: lsdocs_plugin_sdk::protocol::FragmentContext,
) -> lsdocs_plugin_sdk::protocol::ParseResult {
    let fragment = lsdocs_plugin_sdk::protocol::Fragment {
        context,
        ..Default::default()
    };
    parse_fragment(text, fragment).await
}

/// Parses `text` as [`fragment`] does.
async fn parse_fragment(
    text: &str,
    fragment: lsdocs_plugin_sdk::protocol::Fragment,
) -> lsdocs_plugin_sdk::protocol::ParseResult {
    use lsdocs_plugin_sdk::Parser as _;
    use lsdocs_plugin_sdk::protocol::{Origin, ParseParams};
    let plugin = crate::plugin();
    let setup = plugin.setup(&Default::default()).unwrap();
    let ctx = lsdocs_plugin_sdk::testing::context(&setup);
    crate::Rst::default()
        .parse(
            ParseParams {
                source: "page.md".into(),
                text: text.into(),
                fragment: Some(fragment),
                origin: Some(Origin {
                    source: "page.md".into(),
                    offset: 100,
                    ..Default::default()
                }),
                ..Default::default()
            },
            &ctx,
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn an_unknown_preset_changes_nothing() {
    use lsdocs_plugin_sdk::protocol::{Fragment, FragmentContext};
    let text = "Use \\c foo and *this*.\n";
    let named = Fragment {
        context: FragmentContext::Block,
        dialect_preset: Some("doxygen".into()),
    };
    let with = parse_fragment(text, named).await;
    let without = fragment(text, FragmentContext::Block).await;
    assert_eq!(with.document.children, without.document.children);
    assert_eq!(with.diagnostics, without.diagnostics);
}

#[tokio::test]
async fn block_fragments_keep_field_lists_and_sections() {
    use lsdocs_plugin_sdk::protocol::FragmentContext;
    let result = fragment(
        ":author: Me\n\nTitle\n=====\n\nText.\n",
        FragmentContext::Block,
    )
    .await;
    let mut document = Document::new("page.md");
    document.children = result.document.children;
    // The field list stays (no docinfo), the title makes a section.
    assert_eq!(
        kinds(&document)[..2],
        ["definition_list".to_owned(), "definition_term".to_owned()],
        "{:?}",
        kinds(&document)
    );
    assert!(document.metadata.is_empty());
    assert!(kinds(&document).contains(&"section".to_owned()));
}

#[tokio::test]
async fn inline_fragments_and_origin() {
    use lsdocs_plugin_sdk::protocol::FragmentContext;
    let result = fragment("Some *text* and `broken <`_", FragmentContext::Inline).await;
    let kinds: Vec<String> = result
        .document
        .children
        .iter()
        .map(|n| n.kind().into_owned())
        .collect();
    assert_eq!(kinds[..3], ["text", "emphasis", "text"], "{kinds:?}");
    // Diagnostics name the origin and are shifted by its offset; node
    // spans stay relative to the text.
    assert!(!result.diagnostics.is_empty());
    for d in &result.diagnostics {
        assert_eq!(d.source.as_deref(), Some("page.md"));
        assert!(d.span.is_none_or(|s| s.start >= 100), "{d:?}");
    }
    assert!(result.document.children[1].span().unwrap().start < 100);
}

/// The `ObjectTarget`s of `d`, as (id, name, display).
fn object_targets(d: &Document) -> Vec<(String, String, Option<String>)> {
    d.descendants()
        .filter_map(|n| match n {
            Node::ObjectTarget(t) => {
                assert_eq!((t.domain.as_str(), t.kind.as_str()), ("std", "label"));
                Some((t.id.clone(), t.name.clone(), t.display.clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn explicit_label_is_an_object_target() {
    let (d, diagnostics) = doc(".. _My Label:\n\nA paragraph.\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        object_targets(&d),
        [("my-label".into(), "my label".into(), None)]
    );
    assert!(!kinds(&d).contains(&"anchor".to_owned()), "{d:?}");
}

#[test]
fn external_and_indirect_targets_are_not_labels() {
    let (d, diagnostics) = doc(".. _python: https://www.python.org/
.. _snake: python_

         Use python_ and snake_.

.. _local:

A paragraph.
");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    // Only the internal one: the others name URLs, not places in the page.
    assert_eq!(object_targets(&d), [("local".into(), "local".into(), None)]);
}

#[test]
fn section_label_is_an_object_target_with_its_title() {
    let (d, diagnostics) = doc(".. _intro:\n\nIntroduction\n============\n\nText.\n");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let Node::Section(s) = &d.children[0] else {
        panic!("{d:?}")
    };
    assert_eq!(s.id.as_deref(), Some("intro"));
    // Inside the section, after its heading.
    assert!(matches!(s.children[1], Node::ObjectTarget(_)), "{s:?}");
    assert_eq!(
        object_targets(&d),
        [("intro".into(), "intro".into(), Some("Introduction".into()))]
    );
}

/// The plugin is a parser only: it declares no hooks and defines no
/// roles, directives or node kinds (those come from other plugins and
/// reach it as `syntax`). A change here is a visible diff.
#[test]
fn declares_hooks() {
    let caps = crate::plugin().capabilities();
    assert!(caps.hooks.is_empty(), "{:?}", caps.hooks);
    assert_eq!(caps.defines, Default::default());
    assert_eq!(caps.parse.unwrap().extensions, ["rst"]);
}

/// Every node of `kind` in `doc`, as JSON without spans.
fn all_of(doc: &Document, kind: &str) -> Vec<serde_json::Value> {
    doc.descendants()
        .filter(|n| n.kind() == kind)
        .map(|n| {
            let mut v = serde_json::to_value(n).unwrap();
            strip_spans(&mut v);
            v
        })
        .collect()
}

fn strip_spans(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            map.remove("span");
            map.values_mut().for_each(strip_spans);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_spans),
        _ => {}
    }
}

/// A cell's `colspan`, `rowspan`, `header` and text.
type Shape = (Option<u32>, Option<u32>, bool, String);

/// The span and header fields of each cell, row by row.
fn cell_shapes(doc: &Document) -> Vec<Vec<Shape>> {
    doc.descendants()
        .filter_map(|n| match n {
            Node::TableRow(r) => Some(
                r.children
                    .iter()
                    .filter_map(|c| match c {
                        Node::TableCell(c) => {
                            Some((c.colspan, c.rowspan, c.header, plain_text(&c.children)))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn table_spans() {
    let (doc, _) = doc("\
+-----+-----+-----+
| a         | b   |
+-----+-----+     +
| c   | d   |     |
+-----+-----+-----+
");
    assert_eq!(
        cell_shapes(&doc),
        [
            vec![
                (Some(2), None, false, "a".to_owned()),
                (None, Some(2), false, "b".to_owned()),
            ],
            vec![
                (None, None, false, "c".to_owned()),
                (None, None, false, "d".to_owned()),
            ],
        ]
    );
}

#[test]
fn stub_columns() {
    let (doc, _) = doc_with_stub();
    assert_eq!(
        cell_shapes(&doc),
        [
            vec![
                (None, None, true, "k".to_owned()),
                (None, None, false, "v".to_owned()),
            ],
            vec![
                (None, None, true, "m".to_owned()),
                (None, None, false, "n".to_owned()),
            ],
        ]
    );
}

fn doc_with_stub() -> (Document, Vec<Diagnostic>) {
    doc("\
.. list-table::
   :stub-columns: 1

   * - k
     - v
   * - m
     - n
")
}

#[test]
fn image_size_and_scale() {
    let (doc, _) = doc("\
.. image:: a.png
   :width: 200
   :align: left

.. image:: b.png
   :width: 200px
   :height: 3em
   :scale: 50

.. image:: c.png
   :width: 50%
   :scale: 50

.. image:: d.png
   :scale: 50

An |icon| inline.

.. |icon| image:: e.png
   :align: middle
");
    let images = all_of(&doc, "image");
    assert_eq!(images[0]["width"], json!("200px"));
    assert_eq!(images[0]["align"], json!("left"));
    assert_eq!(images[4]["align"], json!("middle"));
    assert_eq!(images[1]["width"], json!("100px"));
    assert_eq!(images[1]["height"], json!("1.5em"));
    assert_eq!(images[2]["width"], json!("25%"));
    assert_eq!(
        images[3],
        json!({"type": "image", "url": "d.png", "alt": ""})
    );
}

#[test]
fn figure_width_and_align() {
    let (doc, _) = doc("\
.. figure:: a.png
   :figwidth: 60%
   :align: right
   :width: 100px

   Caption.
");
    let figure = &all_of(&doc, "figure")[0];
    assert_eq!(figure["width"], json!("60%"));
    assert_eq!(figure["align"], json!("right"));
    let image = &figure["children"][0];
    assert_eq!(image["width"], json!("100px"));
    assert_eq!(image.get("align"), None);
}

#[test]
fn inline_semantics() {
    let (doc, _) = doc("\
.. role:: red
   :class: red

H\\ :sub:`2`\\ O, x\\ :sup:`2`, :abbreviation:`HTML`, :acronym:`NASA`,
:title-reference:`Dune`, `Dune`, :red:`hot`.
");
    let para = &all_of(&doc, "paragraph")[0]["children"];
    let kinds: Vec<_> = para
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["type"] != "text")
        .cloned()
        .collect();
    let inline = |kind: &str, tag: &str, text: &str| {
        json!({"type": "custom", "kind": kind,
               "attrs": {"inline": true, "html_tag": tag},
               "children": [{"type": "text", "value": text}]})
    };
    assert_eq!(
        kinds,
        [
            json!({"type": "subscript", "children": [{"type": "text", "value": "2"}]}),
            json!({"type": "superscript", "children": [{"type": "text", "value": "2"}]}),
            inline("abbreviation", "abbr", "HTML"),
            inline("acronym", "abbr", "NASA"),
            inline("title_reference", "cite", "Dune"),
            inline("title_reference", "cite", "Dune"),
            json!({"type": "custom", "kind": "inline",
                   "attrs": {"inline": true, "html_tag": "span", "classes": ["red"]},
                   "children": [{"type": "text", "value": "hot"}]}),
        ]
    );
}
