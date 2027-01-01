//! `:collapsible:` on admonitions, the `collapsible_admonitions` setting.

#![allow(clippy::unwrap_used)]

use lsdocs_rst::{Element, Kind, Parser, Settings};

fn parse(text: &str) -> Element {
    Parser::new()
        .settings(Settings {
            collapsible_admonitions: true,
            ..Settings::default()
        })
        .parse(text)
}

#[test]
fn docutils_has_no_collapsible() {
    assert!(!Settings::default().collapsible_admonitions);
    for text in [
        ".. note::\n   :collapsible:\n\n   Text.\n",
        ".. admonition:: Mine\n   :collapsible: open\n\n   Text.\n",
    ] {
        let doc = Parser::new().parse(text);
        assert!(
            doc.astext().contains("unknown option: \"collapsible\""),
            "{}",
            doc.pformat()
        );
    }
}

#[test]
fn the_option_is_kept_as_written() {
    for (option, kept) in [
        (":collapsible: open", "open"),
        (":collapsible: Closed", "Closed"),
        (":collapsible:", ""),
    ] {
        for (directive, kind) in [
            ("note::", Kind::Note),
            ("WARNING::", Kind::Warning),
            ("admonition:: Mine", Kind::Admonition),
        ] {
            let doc = parse(&format!(".. {directive}\n   {option}\n\n   Text.\n"));
            let node = doc.descendants().find(|e| e.kind == kind).unwrap();
            assert_eq!(node.attributes.get_str("collapsible"), Some(kept));
        }
    }
    let doc = parse(".. note:: Text.\n");
    assert!(!doc.pformat().contains("collapsible"), "{}", doc.pformat());
}

#[test]
fn only_admonitions_take_it() {
    let doc = parse(".. topic:: Mine\n   :collapsible: open\n\n   Text.\n");
    assert!(
        doc.astext().contains("unknown option: \"collapsible\""),
        "{}",
        doc.pformat()
    );
}
