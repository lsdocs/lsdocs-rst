# rst-linter

A reStructuredText linter whose findings carry fixes. Its defaults are
opinionated: they aim to help you write reStructuredText that reads
well as plain text, not only to flag what the parser rejects.

## Command

```sh
rst-linter [PATHS...] [--config FILE] [--fix] [--format text|json] [--level error|warning|info|hint]
```

Directories are searched for `*.rst` (hidden directories skipped). Each
finding prints as `path:line:col: severity[rule]: message`; parser
messages print under `parser`. The exit code is 1 when anything at
`--level` (default `warning`) or above is reported, 2 on a config or I/O
error. `--fix` applies the safe fixes and reports what remains.

The same command runs as parser-rst's plugin command, with the same
arguments: `lsdocs rst-linter ...` in an lsdocs project, or
`lsdocs-parser-rst rst-linter ...` (see
[lsdocs-parser-rst](../parser-rst/README.md)).

## Rules

All are on by default. In fragments (`lint_fragment`: doc comments, embedded
blocks) the rules about whole files, `crlf`, `final-newline` and
`line-length`, are skipped.

| Rule | Finds | Fix |
|------|-------|-----|
| `trailing-whitespace` | spaces or tabs at a line's end | remove |
| `tab-indent` | tabs in indentation | expand (tab stops of 8) |
| `crlf` | CRLF line endings | LF |
| `final-newline` | no newline at the end | add |
| `line-length` | lines over `max` (79) characters, except lines with no inner whitespace, URLs, literal blocks and targets | none |
| `blank-line-around-block` | blocks with no blank line between them | insert |
| `blank-line-after-directive-header` | directive content right after its header | insert |
| `list-in-paragraph` | a list written straight under a paragraph line | insert a blank line, offered only |
| `role-glued-to-text` | a role glued to a word, so it isn't one | insert a space |
| `default-role` | single backticks (a title reference) | double backticks, offered only |
| `heading-underline-length` | an adornment longer than its title (in display columns) | shorten |

## Config

`rst-linter.toml`, at the project root and in any directory below it.
The files from the root down to a document's directory apply, the
nearest on top: each sets the keys it names, and a rule's table or
`exclude` replaces the outer one. The command looks upward as far as
the nearest directory holding `.git`.

```toml
exclude = ["generated/**"]  # relative to the root

[rules]
default-role = false
line-length = { max = 100, severity = "info" }
```

## Suppression comments

```rst
.. rst-linter: disable=line-length,default-role

This block is not checked for those rules.
```

`disable` covers the next block, `disable-file` the whole file; without
`=` they cover every rule. rstcheck's comments are honoured too:
`ignore-next-code-block`; `ignore-directives`, `ignore-roles` and
`ignore-substitutions` drop the matching parser messages; and
`ignore-languages` is accepted.
