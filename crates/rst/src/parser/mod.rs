//! The reStructuredText parser: a port of docutils' state machine
//! (`docutils.parsers.rst.states`).
//!
//! Supported so far: the block structure (sections, transitions,
//! paragraphs, block quotes, bullet, enumerated, definition, field and
//! option lists, literal, line and doctest blocks, footnotes, citations,
//! hyperlink targets, substitution definitions, comments and tables),
//! inline markup (docutils' `Inliner`, with the standard roles), and the
//! standard directives, plus directives and roles the caller registers.

mod body;
mod directives;
mod document;
mod explicit;
mod inline;
mod machine;
mod roles;

pub use directives::{standard_directives, standard_spec};
pub use roles::standard_roles;
mod table;
mod text;
mod transforms;

use std::collections::HashMap;
use std::sync::Arc;

pub(crate) use directives::DirectiveRun;
pub(crate) use roles::RoleRun;

use crate::extension::{Directive, Role};
use crate::files::FileLoader;
use crate::lines::lines_with;
use crate::nodes::{Element, Kind, Span};
use crate::settings::Settings;

/// Directives and roles the caller added, and settings for them.
#[derive(Clone, Default)]
pub(crate) struct Extensions {
    /// By lower-case name.
    pub(crate) directives: HashMap<String, Arc<dyn Directive>>,
    /// By lower-case name.
    pub(crate) roles: HashMap<String, Arc<dyn Role>>,
    /// Keep unknown directives as generic nodes instead of reporting them.
    pub(crate) keep_unknown: bool,
    /// Leave `include :parser:` to the caller as a `foreign` element.
    pub(crate) foreign_include: bool,
    /// Run docutils' transforms after parsing.
    pub(crate) transforms: bool,
    /// Reads files for `include` and the `:file:` options.
    pub(crate) loader: Option<Arc<dyn FileLoader>>,
    /// The docutils settings.
    pub(crate) settings: Settings,
}

/// Parses reStructuredText. Settings such as the source name are set on the
/// parser; [`crate::parse`] uses the defaults.
#[derive(Clone, Default)]
pub struct Parser {
    source: Option<String>,
    extensions: Arc<Extensions>,
}

impl std::fmt::Debug for Parser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut directives: Vec<&String> = self.extensions.directives.keys().collect();
        let mut roles: Vec<&String> = self.extensions.roles.keys().collect();
        directives.sort();
        roles.sort();
        f.debug_struct("Parser")
            .field("source", &self.source)
            .field("directives", &directives)
            .field("roles", &roles)
            .field("keep_unknown_directives", &self.extensions.keep_unknown)
            .field("transforms", &self.extensions.transforms)
            .field("file_loader", &self.extensions.loader.is_some())
            .field("settings", &self.extensions.settings)
            .finish()
    }
}

impl Parser {
    /// A parser with the default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Names the input; the document's `source` attribute, used in
    /// messages.
    pub fn source(mut self, name: impl Into<String>) -> Self {
        self.source = Some(name.into());
        self
    }

    /// Adds a directive under `name` (case-insensitive). It takes
    /// precedence over a standard directive of the same name.
    pub fn directive(mut self, name: &str, directive: impl Directive + 'static) -> Self {
        Arc::make_mut(&mut self.extensions)
            .directives
            .insert(name.to_lowercase(), Arc::new(directive));
        self
    }

    /// Adds an interpreted text role under `name` (case-insensitive). It
    /// takes precedence over a standard role of the same name. A name
    /// `<domain>:*` (e.g. `py:*`) covers every role of that domain not
    /// added by name (`py:func`, ...); [`RoleContext::name`] says which.
    ///
    /// [`RoleContext::name`]: crate::RoleContext::name
    pub fn role(mut self, name: &str, role: impl Role + 'static) -> Self {
        Arc::make_mut(&mut self.extensions)
            .roles
            .insert(name.to_lowercase(), Arc::new(role));
        self
    }

    /// With `keep`, a directive without an implementation becomes an
    /// element of kind `directive` (its `name` and `argument` as
    /// attributes, its options as a field list, its content as a literal
    /// block) for the caller to handle. Without (the default), it is
    /// reported as docutils reports it: an INFO and an ERROR message.
    pub fn keep_unknown_directives(mut self, keep: bool) -> Self {
        Arc::make_mut(&mut self.extensions).keep_unknown = keep;
        self
    }

    /// With `foreign`, `include` with a `:parser:` option reads and clips
    /// the file as usual, then becomes an element of kind `foreign` for
    /// the caller to parse with that parser: its `parser` (the option's
    /// value), `source` (the file's path) and, if a clipping option
    /// selected part of the file, `clipped` as attributes, the clipped
    /// text as its one text child, and the directive's span. (docutils
    /// parses such text into a separate document, with that document's own
    /// transforms, and inserts its children.) `:literal:` and `:code:` take
    /// precedence, as in docutils. Without (the default), the option is
    /// reported as unsupported.
    pub fn foreign_include(mut self, foreign: bool) -> Self {
        Arc::make_mut(&mut self.extensions).foreign_include = foreign;
        self
    }

    /// Lets directives read files through `loader`: `include`, and `raw`
    /// and `csv-table` with a `:file:` or `:url:` option. Without a loader
    /// (the default), they are reported as disabled, as docutils does
    /// with `file_insertion_enabled` off.
    ///
    /// Nodes from an included file have an empty span at the start of
    /// the `include` directive, so spans always refer to the parsed text;
    /// messages about included text give the included file's name and
    /// line.
    pub fn file_loader(mut self, loader: impl FileLoader + 'static) -> Self {
        Arc::make_mut(&mut self.extensions).loader = Some(Arc::new(loader));
        self
    }

    /// With `transforms`, the tree is also transformed the way docutils'
    /// `publish_doctree` does it: references resolved, footnotes numbered,
    /// substitutions replaced, `pending` elements processed. Without (the
    /// default), it is the parser's tree, as docutils' parser returns it.
    pub fn transforms(mut self, transforms: bool) -> Self {
        Arc::make_mut(&mut self.extensions).transforms = transforms;
        self
    }

    /// Uses `settings`, docutils' settings, instead of the defaults. The
    /// shorthands below change one setting each.
    pub fn settings(mut self, settings: Settings) -> Self {
        Arc::make_mut(&mut self.extensions).settings = settings;
        self
    }

    /// The settings in use.
    pub fn current_settings(&self) -> &Settings {
        &self.extensions.settings
    }

    /// With `doctitle` (the default), the transforms make a lone
    /// top-level section the document's title (and a lone subsection its
    /// subtitle): [`Settings::doctitle_xform`]. Without, the section
    /// stays, as in Sphinx.
    pub fn doctitle(mut self, doctitle: bool) -> Self {
        Arc::make_mut(&mut self.extensions).settings.doctitle_xform = doctitle;
        self
    }

    /// Parses `text` into a document: an element of kind
    /// [`Kind::Document`]. Problems are reported as `system_message`
    /// elements in the tree; parsing itself never fails.
    pub fn parse(&self, text: &str) -> Element {
        self.parse_with_messages(text).0
    }

    /// [`Parser::parse`], plus the messages docutils' transforms report
    /// without putting them in the tree (`problematic` elements refer to
    /// them by id), such as unknown target names.
    pub fn parse_with_messages(&self, text: &str) -> (Element, Vec<Element>) {
        let mut root = Element::new(Kind::Document).with_span(Span::new(0, text.len()));
        if let Some(source) = &self.source {
            root.attributes.set("source", source.as_str());
        }
        let settings = &self.extensions.settings;
        let lines = lines_with(text, settings.tab_width, None, None);
        let mut doc = document::Document::new(root, self.source.clone());
        doc.extensions = self.extensions.clone();
        // docutils refuses to parse input with very long lines.
        if let Some(i) = lines
            .iter()
            .position(|l| l.text.chars().count() > settings.line_length_limit)
        {
            let msg = doc.message(
                document::ERROR,
                &format!("Line {} exceeds the line-length-limit.", i + 1),
                Vec::new(),
                document::At::Exact(None),
            );
            doc.append(msg);
        } else {
            let mut top = machine::Machine::top(&mut doc, lines);
            top.run(&mut doc, machine::State::Body);
        }
        let (mut root, messages) = doc.finish(self.extensions.transforms);
        root.span = Some(Span::new(0, text.len()));
        (root, messages)
    }
}
