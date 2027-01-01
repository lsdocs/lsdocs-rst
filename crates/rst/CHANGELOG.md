# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-rst/compare/lsdocs-rst/v0.1.0...lsdocs-rst/v0.2.0) - 2027-01-01

### Added

- admonitions fold, and take their kind from their class ([#91](https://github.com/lsdocs/lsdocs-rst/pull/91))
- rst-linter, a linter whose findings carry fixes ([#70](https://github.com/lsdocs/lsdocs-rst/pull/70))
- *(rst)* bundle docutils' standard include files ([#67](https://github.com/lsdocs/lsdocs-rst/pull/67))
- let a registered role cover a domain (py:*) ([#58](https://github.com/lsdocs/lsdocs-rst/pull/58))
- *(parser-rst)* include :parser: through host/parse, fragment requests ([#51](https://github.com/lsdocs/lsdocs-rst/pull/51))
- *(rst)* task lists, on by default in the lsdocs plugin ([#46](https://github.com/lsdocs/lsdocs-rst/pull/46))

### Fixed

- *(rst-linter)* no blank-line findings on tables and directive arguments ([#75](https://github.com/lsdocs/lsdocs-rst/pull/75))
- *(rst)* conformance fixes for Unicode digits, case folding and figwidth URIs ([#45](https://github.com/lsdocs/lsdocs-rst/pull/45))

### Other

- [**breaking**] declare built-ins, make directive and role nodes ([#64](https://github.com/lsdocs/lsdocs-rst/pull/64))

## [0.1.0](https://github.com/lsdocs/lsdocs-rst/releases/tag/lsdocs-rst/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-rst/pull/3))
- *(rst)* settings, serde trees and the XML writer (Phase 10b)
- *(parser-rst)* reStructuredText parser plugin (Phase 8e)
- *(rst)* file access through a caller's loader (Phase 8d-4)
- *(rst)* front matter, contents, sectnum and target-notes transforms (Phase 8d-3b)
- *(rst)* docutils' reference and footnote transforms (Phase 8d-3a)
- *(rst)* table directives and the extension API (Phase 8d-2b)
- *(rst)* the standard directives (Phase 8d-2a)
- *(rst)* grid and simple tables (Phase 8d-1)
- *(rst)* inline markup and the standard roles (Phase 8c)
- *(rst)* block structure, a port of docutils' state machine (Phase 8b)
- *(rst)* standalone reStructuredText crate and docutils conformance harness (Phase 8a)

### Other

- deny unwrap, expect and panic outside tests
