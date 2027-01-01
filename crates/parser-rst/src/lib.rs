//! First-party reStructuredText parser plugin.
//!
//! Parses reStructuredText with `lsdocs-rst` (a port of docutils' parser
//! and transforms) and converts docutils' tree into the shared shape (see
//! "Document shape" in `spec/wire.md`).
//!
//! - **Sections** nest as written. As in Sphinx, a lone top-level title is
//!   not promoted to a document title: it stays a section.
//! - **Metadata:** a field list at the very top of the file (docutils'
//!   bibliographic fields) becomes the document's metadata: `author`,
//!   `date` and the like as strings, `authors` as a list, any other field
//!   under its name in lower case, with `true`, `false` and numbers as
//!   such (as in YAML front matter). A `title` field names the page. `meta` directives go
//!   under `meta`.
//! - **Ids:** labels (`.. _name:`) and `:name:` options become ids (made
//!   as docutils makes them: `My Label` is `my-label`). A section without
//!   a label gets docutils' id only if something in the document links to
//!   it; the host gives the others ids.
//! - **Links:** references resolve as docutils resolves them. Links
//!   across the site (Sphinx's `:ref:` and `:doc:`) are roles the
//!   `sphinx-addons` plugin declares.
//! - **Core kinds:** admonitions, footnotes and citations (as footnotes),
//!   math, figures (a table's title makes it a figure's caption),
//!   definition lists (field and option lists too), line blocks
//!   (paragraphs with line breaks).
//! - **Custom kinds:** topics (`topic`, `contents`, `dedication`,
//!   `abstract`), `sidebar`, `rubric`, `container`, `legend`, `header`
//!   and `footer`. A directive with no implementation becomes a
//!   `directive` node with its `argument`, `options` and `content`, for
//!   plugins to handle.
//! - **Built-ins:** every directive and role of `lsdocs_rst`'s standard
//!   set is declared as the parser's built-ins ([`builtins`]), so a
//!   plugin redefining one must mark it an override.
//! - **Syntax extensions:** directives and roles plugins declare (see
//!   "Syntax extensions" in `spec/wire.md`) are parsed by their
//!   declaration, into `directive` and `role` nodes: a directive's
//!   options are checked and its content parsed if it is markup (an
//!   inline argument is a first `custom:directive_argument` child); a
//!   role keeps its text.
//! - **Diagnostics:** docutils' warnings and errors become warnings, its
//!   severe errors errors; info messages are dropped.
//! - **Files:** `include`, `raw` and `csv-table` read files from the
//!   source directory (docutils' `file_insertion_enabled`, on by
//!   default). The files read (or looked for) are the result's
//!   dependencies, so a cached result is reused only while they are
//!   unchanged.
//!
//! Settings are docutils' own, in `.config/lsdocs/<name>/docutils.conf`
//! (docutils' INI format; see [`conf`](self) for what is read): the
//! `[general]`, `[parsers]` and `[restructuredtext parser]` sections'
//! settings lsdocs-rst implements (`tab_width`, `pep_references`,
//! `raw_enabled`, ...) and `file_insertion_enabled`. Other sections are
//! skipped; docutils settings lsdocs-rst does not implement are reported
//! once, as a warning. Task lists (`- [ ] item`, `- [x] item`; lsdocs-rst's
//! `task_lists`) and `:collapsible:` on admonitions (lsdocs-rst's
//! `collapsible_admonitions`) are on unless set to `no`.

mod conf;
mod convert;
mod descriptions;
mod foreign;
#[cfg(test)]
mod foreign_tests;
mod lint;
#[cfg(test)]
mod lint_tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use lsdocs_plugin_sdk::doctree::Value;
use lsdocs_plugin_sdk::protocol::ConfigInfo;
use lsdocs_plugin_sdk::protocol::{
    ArgumentSyntax, Builtins, ContentSyntax, DirectiveSyntax, OptionSpec, OptionSyntax,
    ParseParams, ParseResult, RoleSyntax, Syntax,
};
use lsdocs_plugin_sdk::{Context, Parser, Plugin, PluginResult, config};
use lsdocs_rst::nodes::{Element, Kind, Node, Text};
use lsdocs_rst::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, OptionKind, OptionValue, Role,
    RoleContext,
};

pub use convert::convert;

/// The plugin, as registered with the host.
pub fn plugin() -> Plugin {
    Plugin::new("parser-rst", env!("CARGO_PKG_VERSION"))
        .settings(load)
        .parser(Rst::default())
        .cacheable()
        .command(
            "rst-linter",
            "Lint reStructuredText files",
            rst_linter_command,
        )
}

/// Reads `.config/lsdocs/<name>/docutils.conf` (missing: docutils'
/// defaults).
fn load(config: &ConfigInfo) -> Result<config::Loaded, String> {
    let relative = config::recommended(config, "docutils.conf");
    let path = std::path::Path::new(&config.dir).join(&relative);
    let parsed = match std::fs::read_to_string(&path) {
        Ok(text) => conf::read(&text, &path.display().to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => conf::Conf::default(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    Ok(config::Loaded {
        settings: serde_json::json!({
            "settings": serde_json::to_value(&parsed.settings).map_err(|e| e.to_string())?,
            "file_insertion_enabled": parsed.file_insertion_enabled,
            "warnings": parsed.warnings,
        }),
        files: std::iter::once(relative)
            .chain(lint::config_files(&config.dir))
            .collect(),
    })
}

/// The reStructuredText parser.
#[derive(Debug, Clone, Default)]
pub struct Rst {
    /// Whether the settings' warnings were reported (once a session).
    warned: Arc<AtomicBool>,
    /// Files being included through the host (`include :parser:`).
    in_flight: foreign::InFlight,
    /// Problems in `rst-linter.toml` files, each with the document that
    /// reports it: the first parsed in the session. That document reports
    /// it on every parse (so a rebuild or a cached result keeps it); no
    /// other document repeats it.
    lint_problems: Arc<Mutex<std::collections::BTreeMap<String, String>>>,
}

/// The docutils settings and `file_insertion_enabled` from the plugin's
/// settings (as [`load`] read them).
fn configured(settings: &Value) -> (lsdocs_rst::Settings, bool) {
    let rst = settings
        .get("settings")
        .and_then(|s| serde_json::from_value(s.clone()).ok())
        .unwrap_or_else(conf::defaults);
    let files = settings
        .get("file_insertion_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    (rst, files)
}

impl Parser for Rst {
    fn extensions(&self) -> Vec<String> {
        vec!["rst".into()]
    }

    fn builtins(&self) -> Builtins {
        builtins()
    }

    async fn parse(&self, params: ParseParams, ctx: &Context) -> PluginResult<ParseResult> {
        if !self.warned.swap(true, Ordering::Relaxed)
            && let Some(Value::Array(warnings)) = ctx.settings().get("warnings")
        {
            for warning in warnings.iter().filter_map(Value::as_str) {
                ctx.warn(warning).await;
            }
        }
        let (mut settings, files) = configured(ctx.settings());
        if params.fragment.is_some() {
            // A fragment has no metadata: a leading field list stays.
            settings.docinfo_xform = false;
        }
        let mut config_problems = Vec::new();
        // Whole documents are linted, and fragments whose origin places
        // their findings (`eval-rst` blocks, doc comments); the config is the
        // one for the file the text comes from.
        let fragment = params.fragment.is_some();
        let lint_config = if !fragment || params.origin.is_some() {
            let project = ctx.project();
            let file = params.origin.as_ref().map_or(&params.source, |o| &o.source);
            let (config, problems) =
                lint::config(project.root.as_deref(), project.source_dir.as_deref(), file);
            let mine: Vec<String> = {
                let mut owners = self
                    .lint_problems
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                problems
                    .into_iter()
                    .filter(|p| {
                        owners
                            .entry(p.clone())
                            .or_insert_with(|| params.source.clone())
                            == &params.source
                    })
                    .collect()
            };
            // Lint diagnostics too: a config typo must not fail `-W`.
            config_problems.extend(mine.into_iter().map(|message| {
                lsdocs_plugin_sdk::protocol::Diagnostic {
                    severity: lsdocs_plugin_sdk::protocol::Severity::Warning,
                    message,
                    code: Some("config".into()),
                    lint: true,
                    ..Default::default()
                }
            }));
            Some((config, fragment))
        } else {
            None
        };
        let source_dir = ctx.project().source_dir.clone().filter(|_| files);
        let mut result = parse_configured(
            &params.source,
            &params.text,
            source_dir.as_deref(),
            &params.syntax,
            settings,
            true,
            lint_config.as_ref().map(|(c, f)| (c, *f)),
        );
        result.diagnostics.extend(config_problems);
        foreign::Fill {
            params: &params,
            ctx,
            in_flight: &self.in_flight,
            diagnostics: &mut result.diagnostics,
            dependencies: &mut result.dependencies,
        }
        .fill(&mut result.document.children, 0)
        .await;
        result.dependencies.sort();
        result.dependencies.dedup();
        Ok(lsdocs_plugin_sdk::fragment::finish(&params, result))
    }
}

/// Standard directives whose content is text, not markup.
const TEXT_CONTENT: &[&str] = &[
    "code",
    "code-block",
    "sourcecode",
    "math",
    "raw",
    "csv-table",
    "parsed-literal",
    "line-block",
    "meta",
];

/// The directives that make an admonition: lsdocs-rst adds the option
/// `collapsible` to docutils'.
const ADMONITIONS: &[&str] = &[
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
];

/// What reStructuredText builds in: every directive and role of
/// `lsdocs_rst`'s standard set, declared as that set parses them.
pub fn builtins() -> Builtins {
    let directives = lsdocs_rst::standard_directives()
        .into_iter()
        .filter_map(|name| {
            let spec = lsdocs_rst::standard_spec(name)?;
            let content = if !spec.has_content {
                ContentSyntax::None
            } else if TEXT_CONTENT.contains(&name) {
                ContentSyntax::Text
            } else {
                ContentSyntax::Blocks
            };
            let mut options = spec.options;
            if ADMONITIONS.contains(&name) {
                options.push(("collapsible".to_owned(), OptionKind::Text));
            }
            Some(DirectiveSyntax {
                name: name.to_owned(),
                required_arguments: u32::try_from(spec.required_arguments).unwrap_or(u32::MAX),
                optional_arguments: u32::try_from(spec.optional_arguments).unwrap_or(u32::MAX),
                final_argument_whitespace: spec.final_argument_whitespace,
                options: options
                    .into_iter()
                    .map(|(option, kind)| {
                        let kind = match kind {
                            OptionKind::Flag => OptionSyntax::Flag,
                            OptionKind::RequiredText => OptionSyntax::Required,
                            _ => OptionSyntax::Value,
                        };
                        let description = descriptions::option(name, &option).map(str::to_owned);
                        (option, OptionSpec { kind, description })
                    })
                    .collect(),
                content,
                description: descriptions::directive(name).map(str::to_owned),
                ..DirectiveSyntax::default()
            })
        })
        .collect();
    let roles = lsdocs_rst::standard_roles()
        .into_iter()
        .map(|name| RoleSyntax {
            name: name.to_owned(),
            description: descriptions::role(name).map(str::to_owned),
        })
        .collect();
    Builtins { directives, roles }
}

/// The `lsdocs-rst` parser the plugin uses: docutils' transforms without
/// the document title, unknown directives kept, task lists on, and the directives and
/// roles of `syntax`; with `source_dir`, files are read from it.
pub fn rst_parser(source: &str, source_dir: Option<&str>, syntax: &Syntax) -> lsdocs_rst::Parser {
    rst_parser_recording(source, source_dir, syntax, None, conf::defaults(), false)
}

/// [`rst_parser`], noting every file directives read (or look for) in
/// `read`.
fn rst_parser_recording(
    source: &str,
    source_dir: Option<&str>,
    syntax: &Syntax,
    read: Option<Arc<Mutex<Reads>>>,
    settings: lsdocs_rst::Settings,
    foreign: bool,
) -> lsdocs_rst::Parser {
    let mut parser = lsdocs_rst::Parser::new()
        .settings(settings)
        .source(source)
        .transforms(true)
        .doctitle(false)
        .keep_unknown_directives(true)
        .foreign_include(foreign);
    for directive in &syntax.directives {
        parser = parser.directive(&directive.name, Declared(directive.clone()));
    }
    for role in &syntax.roles {
        parser = parser.role(&role.name, DeclaredRole);
    }
    if let Some(dir) = source_dir {
        parser = match read {
            Some(read) => parser.file_loader(Recording {
                inner: lsdocs_rst::DirectoryLoader::new(dir),
                dir: dir.to_owned(),
                read,
            }),
            None => parser.file_loader(lsdocs_rst::DirectoryLoader::new(dir)),
        };
    }
    parser
}

/// What a [`Recording`] loader noted.
#[derive(Debug, Default)]
struct Reads {
    /// Every file asked for (or looked for), by full path.
    paths: Vec<String>,
    /// The text of each file read, by the path it was asked for by
    /// (relative to the source directory, as messages name it).
    texts: HashMap<String, String>,
}

/// A loader noting the files it is asked for, and the text of those it
/// reads.
struct Recording {
    inner: lsdocs_rst::DirectoryLoader,
    dir: String,
    read: Arc<Mutex<Reads>>,
}

impl lsdocs_rst::FileLoader for Recording {
    fn read_file(&self, path: &str) -> std::io::Result<Vec<u8>> {
        let full = std::path::Path::new(&self.dir).join(path);
        let result = self.inner.read_file(path);
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        read.paths.push(full.to_string_lossy().replace('\\', "/"));
        if let Ok(bytes) = &result
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            read.texts.insert(path.to_owned(), text.to_owned());
        }
        result
    }
}

/// Parses as [`parse`] does, with the files directives read as the
/// result's dependencies.
pub fn parse_with_dependencies(
    source: &str,
    text: &str,
    source_dir: Option<&str>,
    syntax: &Syntax,
) -> ParseResult {
    parse_configured(
        source,
        text,
        source_dir,
        syntax,
        conf::defaults(),
        false,
        None,
    )
}

/// [`parse_with_dependencies`] with docutils settings.
fn parse_configured(
    source: &str,
    text: &str,
    source_dir: Option<&str>,
    syntax: &Syntax,
    settings: lsdocs_rst::Settings,
    foreign: bool,
    lint_config: Option<(&rst_linter::Config, bool)>,
) -> ParseResult {
    let read = Arc::new(Mutex::new(Reads::default()));
    let parser = rst_parser_recording(
        source,
        source_dir,
        syntax,
        Some(read.clone()),
        settings,
        foreign,
    );
    let (tree, messages) = parser.parse_with_messages(text);
    let read = std::mem::take(&mut *read.lock().unwrap_or_else(PoisonError::into_inner));
    let (document, mut diagnostics) =
        convert::convert_with_included(source, text, &tree, &messages, &read.texts);
    if let Some((config, fragment)) = lint_config {
        lint::lint(source, text, &tree, config, fragment, &mut diagnostics);
    }
    let mut dependencies = read.paths;
    dependencies.sort();
    dependencies.dedup();
    ParseResult {
        document,
        diagnostics,
        dependencies,
    }
}

/// Parses reStructuredText into a document, plus the problems docutils
/// reported. `source` is the file's path relative to the source
/// directory; with `source_dir`, directives may read files from it.
/// `syntax` holds the directives and roles plugins declared.
pub fn parse(
    source: &str,
    text: &str,
    source_dir: Option<&str>,
    syntax: &Syntax,
) -> (
    lsdocs_plugin_sdk::doctree::Document,
    Vec<lsdocs_plugin_sdk::protocol::Diagnostic>,
) {
    let result = parse_configured(
        source,
        text,
        source_dir,
        syntax,
        conf::defaults(),
        false,
        None,
    );
    (result.document, result.diagnostics)
}

/// Element kinds declared directives and roles make, converted to custom
/// nodes.
pub(crate) const DIRECTIVE: &str = "lsdocs-directive";
pub(crate) const ARGUMENT: &str = "lsdocs-directive-argument";
pub(crate) const ROLE: &str = "lsdocs-role";

/// A directive a plugin declared: its parts, parsed as declared, in an
/// element for `convert` to turn into a custom node. Its `attrs`
/// attribute holds the custom node's attributes as JSON.
struct Declared(DirectiveSyntax);

impl Directive for Declared {
    fn spec(&self) -> DirectiveSpec {
        let d = &self.0;
        DirectiveSpec {
            required_arguments: d.required_arguments as usize,
            optional_arguments: d.optional_arguments as usize,
            final_argument_whitespace: d.final_argument_whitespace,
            options: d
                .options
                .iter()
                .map(|(name, spec)| {
                    let kind = match spec.kind {
                        OptionSyntax::Flag => OptionKind::Flag,
                        OptionSyntax::Value => OptionKind::Text,
                        OptionSyntax::Required => OptionKind::RequiredText,
                    };
                    (name.clone(), kind)
                })
                .collect(),
            has_content: d.content != ContentSyntax::None,
        }
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<Node>, DirectiveError> {
        let d = &self.0;
        let mut attrs = serde_json::Map::new();
        let argument = cx.arguments().join(" ");
        if !argument.is_empty() {
            attrs.insert("argument".into(), Value::String(argument.clone()));
        }
        let mut options = serde_json::Map::new();
        for (name, value) in cx.options() {
            let value = match value {
                OptionValue::Flag => Value::Bool(true),
                OptionValue::Text(text) => Value::String(text),
                OptionValue::Int(n) => Value::String(n.to_string()),
                OptionValue::List(items) => Value::String(items.join(" ")),
                _ => continue,
            };
            options.insert(name, value);
        }
        if !options.is_empty() {
            attrs.insert("options".into(), Value::Object(options));
        }
        let mut element =
            Element::new(Kind::Other(DIRECTIVE.into())).with_attr("name", d.name.as_str());
        element.span = cx.span();
        // Also as an attribute of its own, as an unknown directive kept by
        // the parser has it: rst-linter reads it there.
        if !argument.is_empty() {
            element.attributes.set("argument", argument.as_str());
        }
        match d.content {
            ContentSyntax::Text => {
                let content = cx.content();
                if !content.is_empty() {
                    attrs.insert("content".into(), Value::String(content.join("\n")));
                }
            }
            ContentSyntax::Blocks => element = cx.parse_content(element),
            ContentSyntax::None => {}
        }
        let mut out = Vec::new();
        if d.argument == ArgumentSyntax::Inline && !argument.is_empty() {
            let (nodes, messages) = cx.parse_inline(&argument);
            let mut child = Element::new(Kind::Other(ARGUMENT.into())).with_children(nodes);
            child.span = cx.span();
            element.children.insert(0, child.into());
            out.extend(messages.into_iter().map(Node::from));
        }
        let attrs = serde_json::to_string(&attrs).unwrap_or_default();
        element = element.with_attr("attrs", attrs.as_str());
        out.insert(0, element.into());
        Ok(out)
    }
}

/// A role a plugin declared (by name or domain pattern): its name and
/// text, for `convert` to turn into a custom node.
struct DeclaredRole;

impl Role for DeclaredRole {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<Node>, DirectiveError> {
        let text = cx.text();
        let mut node = Element::new(Kind::Other(ROLE.into()))
            // The role as written (lower-cased, as role names are), which
            // a domain pattern (`py:*`) does not say.
            .with_attr("name", cx.name().to_lowercase().as_str())
            .with_attr("text", text.as_str());
        node.span = cx.span();
        node.children.push(Text::new(text, cx.span()).into());
        Ok(vec![node.into()])
    }
}

#[cfg(test)]
mod tests;

/// The `rst-linter` command: what the `rst-linter` binary runs, with the
/// findings on stdout.
fn rst_linter_command(args: Vec<String>, cwd: std::path::PathBuf, _ctx: &Context) -> i32 {
    let args = args.into_iter().map(Into::into).collect();
    rst_linter::cli::run(args, &cwd, &mut std::io::stdout().lock())
}
