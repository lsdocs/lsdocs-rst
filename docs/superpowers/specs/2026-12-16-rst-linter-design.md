# rst-linter: design

Status: draft for review. Tracks lsdocs-rst#34; its main consumer is the
lsdocs language server (lsdocs#16).

## Intent

Help people write reStructuredText, not only tell them what they did
wrong. lsdocs is laying the foundation for reStructuredText to flourish
outside Python's ecosystem; an editor that flags problems as you type and
offers to fix them is the most useful thing a newcomer can get. The
language server is the integration that matters most; a CI check is the
second.

## Goals

- A linter library, `rst-linter`, that checks one reStructuredText file
  and returns findings, each with a rule code, a span, a message that
  says what to write instead, and, where the fix is mechanical, the edit
  that makes it.
- Opinionated defaults: the style rules are on out of the box; projects
  turn rules off or tune them.
- Its own config file, `rst-linter.toml`, following the Dart
  (`analysis_options.yaml`) and JavaScript (ESLint) convention of a
  linter config beside the project's other config.
- A command-line binary, `rst-linter`, in the same crate: lint paths,
  print findings, exit non-zero on findings at or above a level, `--fix`
  to apply the mechanical fixes.
- lsdocs integration through the parser-rst plugin, so builds,
  `lsdocs lint` and the language server all get lint results from the
  parse they already do.
- Suppression comments in our own convention, plus rstcheck's existing
  inline comments for easier migration.

## Non-goals

- A standalone linter for projects that don't use lsdocs (Sphinx
  projects, plain docutils). The crate must not *prevent* this later,
  but nothing here is built for it.
- Markdown; that's rumdl's.
- Whole-file formatting. It's a later phase (see Phasing), reusing the
  rules.
- Checking code inside code blocks (rstcheck's language checks).
- Rules that need the whole project (e.g. consistent heading adornments
  across files). Later phase.

## Anti-goals

- Lock-in to the lsdocs protocol. `rst-linter` depends on the `rst`
  crate (`lsdocs-rst`) and nothing of lsdocs: no protocol `Syntax`, no
  protocol `Diagnostic`. lsdocs adapts to it, not the other way round.
- A second extension system. Directives and roles reach the linter only
  through the parser's own extension API.
- Lint findings changing build outcomes. A build must pass or fail
  exactly as it does without the linter (`-W`/`-E` unaffected).
- Nagging without help. A rule whose finding can't say what to write
  instead doesn't ship.

## Constraints

- Lives in the lsdocs-rst repository as a new workspace crate,
  `crates/rst-linter` (package and binary `rst-linter`). The name
  `rst-lint` is taken: it's restructuredtext-lint's command. `rst-linter`
  is free on crates.io, PyPI and npm.
- Rules work on the parsed tree (`lsdocs_rst::nodes::Element`, with byte
  spans) and the source text together; one parse serves both.
- Follows the org's conventions: `nur ci`, check-dupes (use the `clap`
  version the org already uses), release-plz publishing to crates.io.

## Approaches considered

1. **parser-rst lints during its normal parse** (chosen). parser-rst
   already parses every `.rst` file; it runs `rst-linter` on the same
   tree and source and returns findings with the parser's own messages.
   No second parse and no new protocol request; builds, `lsdocs lint`
   and the language server all get findings from the request they
   already make. Cost: the protocol's `Diagnostic` gains two optional
   fields (below).
2. **A separate lint request in the protocol.** Keeps linting apart from
   building, but adds protocol surface and parses each file twice unless
   the plugin caches. Rejected.
3. **The lsdocs host links `rst-linter` directly.** Simplest wiring, but
   the host would gain RST-specific code and rebuild parser setup from
   plugin declarations, breaking the "parsers are plugins" model.
   Rejected. (It surfaced a backlog item: letting `lsdocs` run a
   plugin's own commands. Tracked in its own issue.)

## Design

### The crate

```text
crates/rst-linter/
  src/lib.rs      lint(), Config, Finding, Fix, Edit, the rule table
  src/config.rs   rst-linter.toml (serde), per-rule settings
  src/suppress.rs suppression comments (ours and rstcheck's)
  src/rules/      one module per rule
  src/main.rs     the rst-linter binary (clap)
```

Public API, in the crate's own terms:

- `lint(source: &str, doc: &Element, config: &Config) -> Vec<Finding>`.
  The caller parses (with whatever directives and roles it registered)
  and passes the tree; the linter never parses on its own, except in the
  binary.
- `Finding { rule: &'static str, severity: Severity, span: Span,
  message: String, fixes: Vec<Fix> }`; `Fix { message: String,
  edits: Vec<Edit> }`; `Edit { span: Span, text: String }`. `Severity` is
  the linter's own (error, warning, info, hint).
- `Config`: loaded from `rst-linter.toml`; `Config::default()` is the
  opinionated default set.
- `apply_fixes(source, findings) -> String`: applies the first fix of
  each finding, skipping edits that overlap an earlier one (rerun to
  converge, as `--fix` does up to a few passes).

Rules are Rust types implementing one trait (name, default severity,
default on/off, `check(&Context) -> Vec<Finding>`), registered in a
static table. `Context` gives the source, the tree, a line index and the
rule's settings.

### Rules in phase 1

All on by default unless noted. Codes are kebab-case names.

**File hygiene** (doc8's D001-D005 territory):

| Rule | Finds | Fix |
|---|---|---|
| `trailing-whitespace` | spaces or tabs at a line's end | remove |
| `tab-indent` | tabs in indentation | expand to spaces |
| `crlf` | carriage returns | remove |
| `final-newline` | no newline at end of file | add |
| `line-length` | lines over `max` (default 79), except lines with no inner whitespace, URLs, literal blocks and targets (as doc8) | none |

**Blank lines** (the maintainer's own habits, made defaults):

| Rule | Finds | Fix |
|---|---|---|
| `blank-line-around-block` | a block element (list, directive, literal block, table, section title, ...) with no blank line before or after it where the syntax allows leaving it out | insert a blank line |
| `blank-line-after-directive-header` | directive content starting directly after the directive's first line, for directives without arguments or options (with them, the spec already requires the blank line) | insert a blank line |
| `list-in-paragraph` | a paragraph line that starts with a list marker: a list written under a paragraph without a blank line became paragraph text | insert a blank line |

**Markup slips** (sphinx-lint territory: markup the parser accepts but
the author probably didn't mean):

| Rule | Finds | Fix |
|---|---|---|
| `role-glued-to-text` | `` word:role:`x` `` or `` :role:`x`word ``: no role was recognized because of the missing space | insert the space |
| `default-role` | single backticks with no role (a title reference by default), which usually meant inline code | to inline code (``` ``x`` ```), offered as a fix, not applied by `--fix` |
| `heading-underline-length` | an adornment longer than its title (docutils only warns when shorter) | match the title's length |

The list is the starting set; the builder may adjust a rule's exact
trigger but not drop a group without asking.

### rst-linter.toml

```toml
# All rules default on; set false to turn one off.
[rules]
line-length = { max = 100 }
default-role = false
blank-line-after-directive-header = { severity = "info" }

# Files to skip, as globs relative to this file.
exclude = ["vendor/**"]
```

The project's `rst-linter.toml` sits at its root; a `rst-linter.toml`
in a subdirectory applies to the files below it, and the nearest one
wins: for each file, settings cascade from the root file down to the
nearest, each overriding the keys it sets (an `exclude` or a rule's
table replaces the outer one). The binary looks up from each file to
the nearest `.git` directory (or the filesystem root); lsdocs from each
file up to the project root. Missing files mean the defaults. Unknown keys
and rule names are themselves reported, so a typo can't silently
do nothing.

### Suppression comments

Comments the parser already ignores:

- `.. rst-linter: disable=rule-a,rule-b` -- the next block (the element
  after the comment).
- `.. rst-linter: disable-file=rule-a` -- the whole file.
- `.. rst-linter: disable` / `disable-file` -- every rule.

Only our own convention names rule codes. For migration, rstcheck's
inline comments (the only existing reStructuredText linter with any) are
honored with their meaning:

| rstcheck comment | Effect here |
|---|---|
| `.. rstcheck: ignore-directives=a,b` | binary only: treat those directive names as known for the file. In lsdocs, unknown directives are the host's to report and the project's plugins decide which exist, so the comment has no effect there |
| `.. rstcheck: ignore-roles=a,b` | the same for roles |
| `.. rstcheck: ignore-substitutions=a,b` | no undefined-substitution finding for those names |
| `.. rstcheck: ignore-next-code-block` | no findings inside the next code block |
| `.. rstcheck: ignore-languages=...` | accepted, no effect (we don't check code) |

`ignore-roles` and `ignore-substitutions` work in both: those messages
are the parser's own, so parser-rst drops the matching parser messages
for that file. doc8, sphinx-lint and
restructuredtext-lint have no inline comments; importing their config
files is a later migration aid, not part of this design.

### The binary

```text
rst-linter [PATHS...] [--config FILE] [--fix] [--format text|json]
           [--level error|warning|info|hint]
```

Parses each file with the `rst` crate's standard directives and roles,
reads `include`d files through `DirectoryLoader`, runs `lint`, prints
`path:line:col: severity rule: message`, and exits 1 when a finding at or
above `--level` (default warning) remains. Parser messages are printed
too, under the code `parser`.

Directives and roles beyond docutils' standard ones are unknown to the
binary. It keeps unknown directives in the tree (as parser-rst does) and
reports each unknown name once per file at info, below the default exit
level, so plugin directives don't fail a CI run on an lsdocs project.
Declaring them in `rst-linter.toml` (`[directives.NAME]` with argument,
options and content kind, mirroring the `rst` crate's `DirectiveSpec`)
is left for when standalone use is wanted; it is not in phase 1.

### lsdocs integration (phase 1)

- **parser-rst** runs `lint` after converting each document, with the
  cascaded `Config` for the file (see rst-linter.toml). The config files
  go into the plugin's settings `files`, so editing one invalidates
  cached parses. Only whole `.rst` documents are linted: fragments
  (reStructuredText in Markdown through `eval-rst`, `include :parser:`)
  are not in phase 1; file-level rules don't apply to a slice, and
  shifting fix spans into the host file needs plugin-sdk work. Each finding becomes a protocol
  `Diagnostic` with `code` = the rule, the finding's severity, its span,
  `lint: true`, and its fixes.
- **Protocol** (`lsdocs-protocol`): `Diagnostic` gains
  - `fixes: Vec<Fix>` (omitted when empty), `Fix { message, edits:
    Vec<Edit { span, text }> }`;
  - `lint: bool` (omitted when false): the finding is a linter's, not a
    build problem.

  Both are generic, so other parsers (Markdown) can use them later.
- **The lsdocs host**, during a build, never counts `lint: true`
  diagnostics as warnings or errors, so `-W`/`-E` and the exit code are
  unchanged. How it logs them depends on where output goes:
  - stderr (where diagnostics go) is a terminal and no `CI` environment
    variable is set: one
    info line summing them up (for example "312 lint findings in 41
    files; `lsdocs lint` lists them"), each finding at debug;
  - otherwise (CI, or output piped or redirected): every finding at
    info.

  Either way, a finding on the same span as a build warning is logged
  at info beside it: it can explain it (e.g. `list-in-paragraph` beside a
  confusing message). `lsdocs lint` (phase 2) and the language server
  (phase 3) show them at their own severity and offer their fixes.

## Phasing

1. `rst-linter` crate (rules above, fixes, config, suppression), its
   binary with `--fix`; protocol `fixes`/`lint` fields; parser-rst
   integration; build logging (summary or every finding, as above).
2. `lsdocs lint`: lint a project, print findings at their severities,
   `--fix`. Until it exists, the build summary's pointer to it
   leads nowhere; phase 2 makes it valid.
3. Language server (lsdocs#16): findings as LSP diagnostics, fixes as
   code actions.
4. A format command applying every rule's fix to whole files, and
   project-wide rules (heading adornments across files).

## Calls made in review

These came up in a builder check and were settled by the author, not the
maintainer; revisit freely:

- rstcheck's `ignore-directives` works only in the binary.
- The binary reports unknown directives once per name per file at info.
- Fragments are not linted in phase 1.
- Cascading config overrides per key; a rule's table or `exclude`
  replaces the outer one.

## Left to the builder

- Exact triggers and messages of each rule, within the tables above.
- The line index, rule trait and module layout.
- How `--fix` converges (pass limit) and how overlapping edits are
  dropped.
- Output formats beyond text and JSON.

## Follow-ups to track

- lsdocs: let the CLI run a plugin's own commands (protocol: plugins
  declare commands). Would give `rst-linter` a home as an lsdocs
  subcommand.
- Declaring directives and roles in `rst-linter.toml` for standalone use.
- Importing doc8 and sphinx-lint config for migration.
