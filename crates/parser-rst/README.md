# lsdocs-parser-rst

The lsdocs plugin parsing reStructuredText, on `lsdocs-rst` (a port of
docutils' parser and transforms). What it does and its settings are in
the lsdocs documentation (https://lsdocs.github.io, "parser-rst").

## The executable

lsdocs has the plugin built in. The `lsdocs-parser-rst` executable is the
same plugin on its own, for a version other than the one built into
lsdocs: install it with `cargo binstall lsdocs-parser-rst`,
`pip install lsdocs-parser-rst` or `npm install -g @lsdocs/parser-rst`,
then use it in place of the built-in with

```toml
[[plugins]]
name = "rst"
command = ["lsdocs-parser-rst", "run-plugin"]
```

It offers one command, `rst-linter`, which runs
[rst-linter](https://github.com/lsdocs/lsdocs-rst/tree/main/crates/rst-linter) with the arguments after it:
`lsdocs rst-linter docs/ --fix` in an lsdocs project, or
`lsdocs-parser-rst rst-linter docs/ --fix` anywhere. `--version` prints
the plugin's version and protocol version.

## Settings

It reads docutils' own configuration file,
`.config/lsdocs/<name>/docutils.conf` (`<name>` being its name in
`lsdocs.toml`): the settings `lsdocs-rst` implements from the
`[general]`, `[parsers]` and `[restructuredtext parser]` sections, and
`file_insertion_enabled`. Other sections are skipped; docutils settings
it does not implement are reported once, as a warning.

Task lists (`- [ ] item`, `- [x] item`, `- [X] item`; also in enumerated
lists) are on: lsdocs-rst's `task_lists` setting, which docutils does not
have and which is off in `lsdocs-rst` itself. Turn them off with

```ini
[restructuredtext parser]
task_lists: no
```

Admonitions have an option that docutils' do not, `:collapsible:`: the
reader can fold the admonition, which starts open for `open` and closed for
`closed`, any other value or none. The first `:class:` of an `admonition` is
its kind, so that `:class: tip` looks like a `tip`. The setting
`collapsible_admonitions`, off in `lsdocs-rst` itself, turns the option off
as above.

## Linting

Each whole `.rst` document is also checked with
[rst-linter](https://github.com/lsdocs/lsdocs-rst/tree/main/crates/rst-linter), configured by the
`rst-linter.toml` files from the project root down to the document's
directory. Its findings are diagnostics with `lint: true`, the rule as
`code` and their fixes: lsdocs never counts them as build warnings or
errors. Fragments (`eval-rst` blocks in Markdown, doc comments) are
linted when they have an `origin`, so findings land in the file the
text comes from, without the rules about whole files; findings in text
with a line map (doc comments) carry no fixes yet
(lsdocs/lsdocs-apidoc#29). Fragments without an origin are not linted.
Problems in a config file are lint diagnostics too (code `config`), once a
session each.
rstcheck's `ignore-roles` and `ignore-substitutions` comments drop the
matching parser messages.

## Known differences from docutils

Keep this list current. Reading `docutils.conf` (`src/conf.rs`):

- Section names are matched case-insensitively; docutils' are
  case-sensitive.
- A continued value (indented lines after a setting) is joined with
  spaces, and blank lines inside it are dropped; docutils keeps the
  line breaks.
- When sections set the same setting, the later one in the file wins;
  docutils ranks them `[general]` < `[parsers]` <
  `[restructuredtext parser]` whatever their order.
- An empty boolean value reads as false; docutils rejects it.
- `task_lists` and `collapsible_admonitions` are lsdocs-rst's own settings,
  not docutils'.
- `doctitle_xform` is always off (lsdocs takes the title itself), so a
  `doctitle_xform` setting is overridden, without a warning.
- Warnings about settings it does not implement are logged at the first
  parse of a session, so a build served entirely from the cache does not
  show them.
