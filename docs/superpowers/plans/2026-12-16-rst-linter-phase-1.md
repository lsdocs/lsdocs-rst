# rst-linter phase 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reStructuredText linter crate and binary, `rst-linter`, whose
findings carry fixes, wired into lsdocs builds through parser-rst without
changing build outcomes.

**Architecture:** `crates/rst-linter` in lsdocs-rst depends only on
`lsdocs-rst` (the parser): callers parse, then `lint(source, tree,
config)` returns findings; a static rule table holds the rules. The
binary parses with the standard set. lsdocs-protocol's `Diagnostic` gains
`fixes` and `lint`; parser-rst runs the linter on whole documents and
returns findings as `lint: true` diagnostics; the lsdocs host never counts
those as warnings or errors and prints them as a summary or in full.

**Tech Stack:** Rust 2024, `lsdocs-rst`, `serde` + `toml` 1.2.1 (config),
`globset` 0.4.19 (`exclude`), `clap` 4.6.7 with `derive` (binary),
`serde_json` (JSON output), nushell `nur` tasks.

**Spec:** `docs/superpowers/specs/2026-12-16-rst-linter-design.md`
(lsdocs-rst). Phase 1 only.

## Global Constraints

- Crate and binary name: `rst-linter`, at `crates/rst-linter`. It depends on `lsdocs-rst` and nothing of lsdocs (no protocol, no plugin-sdk).
- Config file name: `rst-linter.toml`. Cascades from the project root down; the nearest file overrides the keys it sets; a rule's table or `exclude` replaces the outer one whole.
- Rule codes are kebab-case: `trailing-whitespace`, `tab-indent`, `crlf`, `final-newline`, `line-length`, `blank-line-around-block`, `blank-line-after-directive-header`, `list-in-paragraph`, `role-glued-to-text`, `default-role`, `heading-underline-length`. All on by default.
- `line-length` default `max = 79`; exempt: lines with no inner whitespace, lines with `http://` or `https://`, literal blocks, targets.
- Suppression: `.. rst-linter: disable=a,b` (next block), `disable-file=a,b`, bare `disable` / `disable-file` (all rules). rstcheck: `ignore-directives` (binary only), `ignore-roles`, `ignore-substitutions`, `ignore-next-code-block`, `ignore-languages` (no effect).
- Lint findings never change a build's exit code or count toward `-W`/`-E`.
- Build output: stderr is a terminal and `CI` is unset: one info summary line, each finding at debug; otherwise every finding printed. A finding whose span overlaps a non-lint diagnostic's span in the same source is always printed.
- Only whole `.rst` documents are linted (no `params.fragment`).
- Repo conventions (AGENTS.md): Conventional Commits; LF; ASCII-only comments and docs; `missing_docs` on; no `unwrap`/`expect`/`panic` outside tests; deps in `[workspace.dependencies]`; `Apache-2.0 OR MIT`; `nur ci` before every commit.
- One PR per repository, never merged by the implementer. Cross-repo builds use `nur link ../<repo>` until the upstream PR merges.

## Review Focus

- A file with CRLF line endings: every other rule's spans and fixes must still land on the right bytes, and `crlf`'s fix plus the others applied by `--fix` must converge (test `crlf_file_fixes_converge`, Task 6).
- Non-ASCII text (multi-byte UTF-8) before a finding: spans are byte offsets, columns printed by the binary count characters, and no edit splits a character (test `spans_survive_multibyte_text`, Task 2).
- A `rst-linter.toml` with a typo'd rule name or a wrong value type: reported as a finding/error naming the key, not silently ignored and not a crash (test `unknown_rule_is_reported`, Task 1).
- Overlapping fixes from two rules on the same line (e.g. `trailing-whitespace` and `final-newline` at EOF): `apply_fixes` keeps the first, a second pass applies the rest, output is identical to fixing one at a time (test `overlapping_fixes_converge`, Task 1).
- An lsdocs build of a project with hundreds of findings in an interactive terminal: one summary line, exit code unchanged, `-W` still passes (test `lint_findings_do_not_fail_the_build`, Task 9).

---

### Task 1: rst-linter crate skeleton, types, config, fixes

**Files:**
- Create: `crates/rst-linter/Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/fix.rs`, `src/rules/mod.rs`
- Modify: root `Cargo.toml` (`[workspace.dependencies]`: `toml = "1.2.1"`, `globset = "0.4.19"`, `clap = { version = "4.6.7", features = ["derive"] }`, `rst-linter = { path = "crates/rst-linter", version = "0.1.0" }`)
- Test: inline `#[cfg(test)] mod tests` in each file

**Interfaces:**
- Produces:
  - `pub enum Severity { Error, Warning, Info, Hint }` (serde `snake_case`).
  - `pub struct Edit { pub span: lsdocs_rst::nodes::Span, pub text: String }`
  - `pub struct Fix { pub message: String, pub edits: Vec<Edit>, pub safe: bool }` (`safe == false`: offered, never applied by `--fix`; used by `default-role`).
  - `pub struct Finding { pub rule: &'static str, pub severity: Severity, pub span: Span, pub message: String, pub fixes: Vec<Fix> }`
  - `pub struct Config` with `pub fn from_toml(text: &str) -> Result<(Config, Vec<String>), String>` (second item: problems such as unknown rule names), `pub fn overlay(&self, nearer: &Config) -> Config`, `pub fn excluded(&self, relative_path: &str) -> bool`, and `impl Default` = every rule on at its default severity. Per rule: `enabled: bool`, `severity: Option<Severity>`, rule-specific options as `toml::Table`.
  - `pub fn lint(source: &str, doc: &lsdocs_rst::nodes::Element, config: &Config) -> Vec<Finding>` (findings sorted by span start).
  - `pub fn apply_fixes(source: &str, findings: &[Finding]) -> (String, usize)`: applies each finding's first *safe* fix, skipping any whose edits overlap an already-applied edit; returns the new text and how many fixes were applied.
  - `pub(crate) trait Rule: Sync { fn name(&self) -> &'static str; fn default_severity(&self) -> Severity; fn check(&self, cx: &Context<'_>) -> Vec<Finding>; }` and `pub(crate) struct Context<'a> { pub source: &'a str, pub doc: &'a Element, pub lines: Vec<lsdocs_rst::lines::Line>, pub options: &'a toml::Table }` (use the crate's existing `lines::lines`). `pub(crate) static RULES: &[&dyn Rule]` in `rules/mod.rs`, empty in this task.

- [ ] **Step 1: Failing tests** in `config.rs` and `fix.rs`:
  - `defaults_enable_every_rule`: `Config::default()` reports `enabled` for every name in `RULES` (vacuous now; kept for later tasks).
  - `unknown_rule_is_reported`: `Config::from_toml("[rules]\nline-lenght = false\n")` returns `Ok` with a problem string containing `line-lenght`; `"[rules]\nline-length = 3\n"` returns a problem naming `line-length` (wrong type).
  - `nearer_config_overrides_per_key`: root `[rules]\nline-length = { max = 100 }\ndefault-role = false`, nearer `[rules]\nline-length = { max = 120 }`; overlay gives max 120 and `default-role` still off. Nearer `exclude = ["b/**"]` replaces root `exclude = ["a/**"]`.
  - `overlapping_fixes_converge`: source `"a  \n"` with two findings whose safe fixes edit spans 1..3 and 2..4; first `apply_fixes` applies 1, second pass on the result applies the rest; final text equals applying them one at a time in order.
  - `unsafe_fixes_are_not_applied`: a finding whose only fix has `safe: false` leaves the text unchanged and count 0.
- [ ] **Step 2:** `cargo test -p rst-linter` -- Expected: compile errors / failures for the missing items.
- [ ] **Step 3:** Implement the items in Interfaces. `rules` keys are rule names; a value is `true`/`false` or a table with optional `severity` and the rule's options. Unknown top-level keys are problems too.
- [ ] **Step 4:** `cargo test -p rst-linter` -- Expected: all pass. Then `nur ci` -- Expected: exit 0 (check-dupes OK with the org's `clap`/`toml`/`globset` versions).
- [ ] **Step 5:** Commit `feat(rst-linter): crate with findings, fixes and config`.

### Task 2: File hygiene rules

**Files:** Create `crates/rst-linter/src/rules/hygiene.rs`; modify `rules/mod.rs` (register).

**Interfaces:** Consumes `Rule`, `Context`, `Finding`, `Fix`, `Edit` (Task 1). Produces rules `trailing-whitespace`, `tab-indent`, `crlf`, `final-newline`, `line-length`.

- [ ] **Step 1: Failing tests** (each parses with `lsdocs_rst::parse` and calls `lint` with `Config::default()`, asserting rule, span and the text after `apply_fixes`):
  - `trailing_whitespace`: `"Text  \n"` -> one finding span 4..6, fixed `"Text\n"`.
  - `tab_indent`: `".. note::\n\n\tBody.\n"` -> one finding; fixed `".. note::\n\n        Body.\n"` (tab stops of 8, as docutils expands them).
  - `crlf`: `"A\r\nB\r\n"` -> two findings, fixed `"A\nB\n"`.
  - `final_newline`: `"Text"` -> fixed `"Text\n"`; `""` -> no finding.
  - `line_length`: an 80-char paragraph line -> finding with no fix; an 80-char line with no inner space, a line containing `https://`, a line in a literal block (after `::`), and `.. _target: https://...` -> none. `line-length = { max = 100 }` silences the first.
  - `spans_survive_multibyte_text`: `"\u{e9}  \n"` -> `trailing-whitespace` span 2..4 (bytes), fix leaves `"\u{e9}\n"`.
- [ ] **Step 2:** `cargo test -p rst-linter hygiene` -- Expected: FAIL (rules not registered).
- [ ] **Step 3:** Implement the five rules. Messages say what to write: e.g. "remove the trailing spaces", "indent with spaces, not tabs", "use LF line endings", "end the file with a newline", "wrap this line at 79 characters (it has 84)". Literal-block exemption: lines inside the span of a `literal_block` element of the tree.
- [ ] **Step 4:** `cargo test -p rst-linter` -- PASS; `nur ci` -- exit 0.
- [ ] **Step 5:** Commit `feat(rst-linter): file hygiene rules`.

### Task 3: Blank-line rules

**Files:** Create `crates/rst-linter/src/rules/blank_lines.rs`; register.

**Interfaces:** As Task 2. Produces `blank-line-around-block`, `blank-line-after-directive-header`, `list-in-paragraph`.

- [ ] **Step 1: Failing tests:**
  - `blank_line_after_title`: `"Title\n=====\nText.\n"` -> `blank-line-around-block` finding at line 3, fixed `"Title\n=====\n\nText.\n"`; `"Title\n=====\n\nText.\n"` -> none; `"Para.\n.. note:: x\n"` -> none from this rule (docutils already warns there).
  - `blank_line_after_directive_header`: `".. note::\n   Body.\n"` -> finding, fixed `".. note::\n\n   Body.\n"`; `".. note:: Body.\n"` (content on the first line) -> none; `".. image:: a.png\n   :alt: x\n"` (options, no content) -> none.
  - `list_in_paragraph`: `"Steps:\n- one\n- two\n"` (one paragraph in docutils) -> finding at line 2, fixed `"Steps:\n\n- one\n- two\n"`; `"Steps:\n\n- one\n"` -> none; `"A sentence ending in\n- a dash.\n"` also flags (accepted false positive: the fix message says "if this is a list").
- [ ] **Step 2:** Run -- FAIL.
- [ ] **Step 3:** Implement on the tree: a block element whose first line directly follows the previous sibling's last line (no blank source line between their spans) where docutils allows it (section titles before body, field lists, directives after a paragraph's end are already warnings: skip elements docutils already warns about, i.e. where a `system_message` with "without a blank line" sits at that line). List markers for `list-in-paragraph`: `-`, `*`, `+`, `#.`, `1.`, `1)`, `(1)`, `a.` followed by a space, at the start of a paragraph line after the first.
- [ ] **Step 4:** PASS; `nur ci` exit 0.
- [ ] **Step 5:** Commit `feat(rst-linter): blank line rules`.

### Task 4: Markup slip rules

**Files:** Create `crates/rst-linter/src/rules/markup.rs`; register.

**Interfaces:** As Task 2. Produces `role-glued-to-text`, `default-role`, `heading-underline-length`.

- [ ] **Step 1: Failing tests:**
  - `role_glued_before`: ``"see:py:func:`f`.\n"`` -> finding, fix inserts a space: ``"see :py:func:`f`.\n"``.
  - `role_glued_after`: ``":code:`x`y\n"`` -> finding, fixed ``":code:`x` y\n"``; ``":code:`x`.\n"`` (punctuation) -> none.
  - `default_role`: ``"Use `x` here.\n"`` -> finding with one fix, `safe: false`, edits to ``"Use ``x`` here.\n"``; `apply_fixes` leaves the text unchanged.
  - `heading_underline_length`: `"Title\n=========\n"` -> finding, fixed `"Title\n=====\n"`; with overline `"=========\nTitle\n=========\n"` -> both lines fixed to 5; `"Title\n===\n"` -> no finding from this rule (docutils already warns).
- [ ] **Step 2:** Run -- FAIL.
- [ ] **Step 3:** Implement. `role-glued-to-text` works on text nodes' source spans (the glued forms leave the role unparsed, as text). `default-role` finds `title_reference` elements that came from bare backticks (no `:role:` before them in the source).
- [ ] **Step 4:** PASS; `nur ci` exit 0.
- [ ] **Step 5:** Commit `feat(rst-linter): markup slip rules`.

### Task 5: Suppression comments

**Files:** Create `crates/rst-linter/src/suppress.rs`; modify `lib.rs` (`lint` filters through it).

**Interfaces:**
- Produces `pub struct Suppressions` with `pub fn read(source: &str, doc: &Element) -> Suppressions`, `pub fn allows(&self, rule: &str, span: Span) -> bool`, and the rstcheck lists `pub ignored_directives: Vec<String>`, `pub ignored_roles: Vec<String>`, `pub ignored_substitutions: Vec<String>` for callers (binary, parser-rst) to filter parser messages with.

- [ ] **Step 1: Failing tests:**
  - `disable_next_block`: `".. rst-linter: disable=trailing-whitespace\n\nText  \n\nMore  \n"` -> only the second paragraph's finding remains.
  - `disable_file`: `".. rst-linter: disable-file=trailing-whitespace\n\nA  \n\nB  \n"` -> none.
  - `bare_disable_all`: `".. rst-linter: disable\n\nTitle\n=========\nText  \n"` -> no findings in that section block.
  - `rstcheck_next_code_block`: `".. rstcheck: ignore-next-code-block\n\n.. code-block:: python\n\n   x = 1  \n"` -> no finding inside the block.
  - `rstcheck_lists`: `".. rstcheck: ignore-directives=foo,bar\n.. rstcheck: ignore-roles=baz\n"` -> `ignored_directives == ["foo","bar"]`, `ignored_roles == ["baz"]`; `ignore-languages=python` accepted, no effect, no problem reported.
- [ ] **Step 2:** Run -- FAIL.
- [ ] **Step 3:** Implement: comments are `comment` elements whose text starts with `rst-linter:` or `rstcheck:`; "next block" = the next sibling element after the comment.
- [ ] **Step 4:** PASS; `nur ci` exit 0.
- [ ] **Step 5:** Commit `feat(rst-linter): suppression comments`.

### Task 6: The `rst-linter` binary

**Files:** Create `crates/rst-linter/src/main.rs`, `src/discover.rs` (config lookup), `crates/rst-linter/tests/cli.rs`; modify `crates/rst-linter/Cargo.toml` (`[[bin]] name = "rst-linter"`); modify `README.md` (repo table row for `crates/rst-linter`, usage, Known limitations: "rst-linter: fragments are not linted; directives outside docutils' standard set are unknown to the binary") and `AGENTS.md` (table row).

**Interfaces:**
- Consumes `lint`, `apply_fixes`, `Config`, `Suppressions`.
- Produces `pub fn config_for(file: &Path, stop_at_git: bool, root: Option<&Path>) -> Result<(Config, Vec<PathBuf>), String>` in `discover.rs` (re-exported from `lib.rs`; parser-rst uses it with `root = Some(project_root)`, `stop_at_git = false`): walks up from the file's directory to `root` (or the nearest directory containing `.git`, or the filesystem root), overlays every `rst-linter.toml` found from outermost to nearest, and returns the config plus the files read.

CLI: `rst-linter [PATHS...] [--config FILE] [--fix] [--format text|json] [--level error|warning|info|hint]`. Directories are walked for `*.rst` (skipping hidden directories and `exclude`d paths). Parser: `lsdocs_rst::Parser::new().source(path).keep_unknown_directives(true).file_loader(DirectoryLoader for the file's dir)`, `parse_with_messages`. Parser messages print under code `parser` at their level (1 info, 2 warning, 3+ error) except unknown roles/substitutions named in rstcheck lists. Each unknown directive name: one `info` line per file, code `unknown-directive`. Text line: `path:line:col: severity[rule]: message` (col counted in characters, 1-based). Exit 1 if any printed item is at or above `--level` (default warning), else 0; 2 on a config or I/O error. `--fix` rewrites files in up to 5 passes, then reports what remains.

- [ ] **Step 1: Failing tests** in `tests/cli.rs` (run the built binary via `env!("CARGO_BIN_EXE_rst-linter")` on files in a temp dir under `target/`):
  - `reports_and_exits_1`: file `"Text  \n"` -> stdout contains `a.rst:1:5: warning[trailing-whitespace]:`, exit 1.
  - `level_error_exits_0`: same file with `--level error` -> exit 0.
  - `fix_rewrites`: `--fix` on `"Title\n=========\nText  \n"` -> file becomes `"Title\n=====\n\nText\n"`, exit 0.
  - `crlf_file_fixes_converge`: `"Title\r\n=========\r\nText  \r\n"` with `--fix` -> `"Title\n=====\n\nText\n"`.
  - `nearest_config_wins`: root `rst-linter.toml` `[rules]\ntrailing-whitespace = false`, `sub/rst-linter.toml` `[rules]\ntrailing-whitespace = true`, `.git/` at root; `sub/a.rst` reports it, `b.rst` does not.
  - `unknown_directive_is_info`: `".. mermaid::\n\n   a --> b\n"` -> one `info[unknown-directive]` line, exit 0.
  - `json_format`: `--format json` prints a JSON array of objects with `path`, `line`, `column`, `severity`, `rule`, `message`, `fixes`.
- [ ] **Step 2:** `cargo test -p rst-linter --test cli` -- FAIL.
- [ ] **Step 3:** Implement `main.rs` and `discover.rs` as above.
- [ ] **Step 4:** PASS; `nur ci` exit 0.
- [ ] **Step 5:** Commit `feat(rst-linter): rst-linter command`. Push branch `feat/rst-linter`, open the lsdocs-rst PR (Tasks 1-6; Task 8 adds to it).

### Task 7: Protocol `Diagnostic.fixes` and `Diagnostic.lint`

**Repository:** lsdocs-protocol (branch off `origin/main`), then compile fixes elsewhere.

**Files:** Modify `crates/protocol/src/lib.rs`; regenerate with `nur gen`; modify `tools/gen/src/examples.rs` (a diagnostic with a fix and `lint: true` in the `diagnostics` fixture); `spec/wire.md` (Diagnostic section: the two fields, and that hosts must not count `lint` diagnostics as build warnings or errors).

**Interfaces:**
- Produces (protocol): `pub struct Fix { pub message: String, pub edits: Vec<TextEdit> }`, `pub struct TextEdit { pub span: Span, pub text: String }` (`TextEdit`, not `Edit`, to avoid clashing with names in plugin code), and on `Diagnostic`: `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub fixes: Vec<Fix>`, `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub lint: bool`.

- [ ] **Step 1: Failing test** `diagnostic_fixes_round_trip` in the protocol's tests: JSON `{"severity":"info","message":"m","code":"crlf","lint":true,"fixes":[{"message":"use LF","edits":[{"span":{"start":1,"end":2},"text":""}]}]}` round-trips; `{"severity":"warning","message":"m"}` serializes without `fixes`/`lint`.
- [ ] **Step 2:** Run -- FAIL; implement; `nur gen`; `nur ci` -- exit 0. Commit `feat!: diagnostics carry fixes and a lint flag`; PR.
- [ ] **Step 3:** Compile sweep with the protocol linked: exact `Diagnostic { ... }` literals without `..` break in lsdocs-markdown (5), lsdocs-rst (3) and lsdocs (9 on main). Add `..Default::default()` in lsdocs-markdown on a `fix/` branch (PR, merge after the protocol and a plugin-sdk bump); lsdocs-rst's go in Task 8, lsdocs' in Task 9. Re-run the sweep over every org repo listed in AGENTS.md's dependency map (`cargo check --workspace --all-targets` with links) and record any other breakage as a ruling.

### Task 8: parser-rst runs the linter

**Repository:** lsdocs-rst, same branch as Tasks 1-6.

**Files:** Modify `crates/parser-rst/Cargo.toml` (`rst-linter.workspace = true`), `src/lib.rs` (settings load, parse), `src/convert.rs` (existing `Diagnostic` literals get `..Default::default()`), `src/tests.rs`; `crates/parser-rst/README.md` or root README (parser-rst section: linting, config location, fragments not linted).

**Interfaces:**
- Consumes `rst_linter::{lint, Config, config_for, Suppressions, Finding, Severity}` and protocol `Fix`, `TextEdit`, `Diagnostic.lint`.
- Produces `fn findings_to_diagnostics(source: &str, findings: Vec<rst_linter::Finding>) -> Vec<Diagnostic>` (private): `code = Some(rule)`, severity mapped one to one, `span`, `source`, `lint: true`, fixes mapped (all fixes, safe or not).

- [ ] **Step 1: Failing tests** in `tests.rs`:
  - `lint_findings_are_lint_diagnostics`: parse `"Text  \n"` through the plugin path with a temp project root and no config -> one diagnostic with `code == Some("trailing-whitespace")`, `lint == true`, one fix with one edit.
  - `config_turns_rules_off`: same with `rst-linter.toml` `[rules]\ntrailing-whitespace = false` at the root -> no lint diagnostics.
  - `fragments_are_not_linted`: a parse with `params.fragment = Some(..)` -> no `lint` diagnostics.
  - `rstcheck_roles_drop_parser_messages`: ``".. rstcheck: ignore-roles=foo\n\n:foo:`x`\n"`` -> no parser diagnostic about role `foo`.
- [ ] **Step 2:** Run -- FAIL.
- [ ] **Step 3:** Implement. Settings `load`: also find every `rst-linter.toml` under the project root (`ProjectInfo.root`; skip hidden directories and the output directory) and add them to `files` (absolute paths) so edits invalidate the cache. `parse`: when `params.fragment.is_none()`, compute the file's config with `config_for(source_dir.join(source), false, Some(root))`, lint the parsed tree, append the diagnostics. A config problem becomes one `warning` diagnostic (not `lint`) naming the file, once per session (like the docutils.conf warnings).
- [ ] **Step 4:** PASS; `nur ci` (with protocol and plugin-sdk linked) exit 0 (run the Python step as `uv run python -m pytest` if the uv trampoline fails, as before).
- [ ] **Step 5:** Commit `feat(parser-rst): lint documents with rst-linter`; push to the same PR.

### Task 9: lsdocs host and CLI

**Repository:** lsdocs (branch off `origin/main`).

**Files:** Modify `crates/host/src/lib.rs` (`BuildReport::has_errors`/`has_warnings` skip `d.lint`; literals get `..Default::default()`), other host files with `Diagnostic` literals, `crates/cli/src/main.rs` and `crates/cli/src/serve.rs` (shared printing moved to a new `crates/cli/src/diagnostics.rs`); docs site `lsdocs.github.io` reference page on diagnostics or CLI (one paragraph: lint findings, the summary, `CI`) in its own PR.

**Interfaces:**
- Produces `pub(crate) fn print_diagnostics(report: &BuildReport, interactive: bool)` in `crates/cli/src/diagnostics.rs`, with `interactive = std::io::stderr().is_terminal() && std::env::var_os("CI").is_none()`. Non-lint diagnostics print as today. Lint ones: interactive -> each at `tracing::debug!`, plus those overlapping a non-lint diagnostic's span in the same source printed with `eprintln!` after it, then one `tracing::info!("{n} lint finding(s) in {m} file(s); run `lsdocs lint` to list them")` when `n > 0`; not interactive -> each printed with `eprintln!` via `format_diagnostic`, with severity shown as `info` regardless of the rule's severity.

- [ ] **Step 1: Failing tests:**
  - `lint_findings_do_not_fail_the_build` (host): a `BuildReport` with one `lint: true` warning and one `lint: true` error -> `has_errors() == false`, `has_warnings() == false`.
  - `interactive_prints_a_summary` (cli, unit test of a pure helper `fn lines(report, interactive) -> Vec<String>` behind `print_diagnostics`): 3 lint findings in 2 files, interactive -> exactly the summary line `3 lint finding(s) in 2 file(s); run \`lsdocs lint\` to list them`; not interactive -> three lines starting `info[`.
  - `overlapping_finding_is_shown`: a non-lint warning on span 5..9 and a lint finding on 7..8 of the same source, interactive -> the warning line, then the finding's line, then the summary.
- [ ] **Step 2:** Run -- FAIL.
- [ ] **Step 3:** Implement as in Interfaces; `serve.rs`'s `print_report` calls the same function.
- [ ] **Step 4:** PASS; `nur ci` (with protocol, plugin-sdk and lsdocs-rst linked) exit 0.
- [ ] **Step 5:** Commit `feat: lint findings never fail a build; summarize them in a terminal`; PR. Docs site PR with the paragraph.

## Merge order

lsdocs-protocol (Task 7) -> plugin-sdk bump -> lsdocs-markdown fix and
lsdocs-rst (Tasks 1-6, 8) -> lsdocs (Task 9) -> docs site. Each
downstream PR is re-pinned with `nur bump` once its upstream merges.
