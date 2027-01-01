# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-rst/compare/lsdocs-parser-rst/v0.1.0...lsdocs-parser-rst/v0.2.0) - 2027-01-01

### Added

- admonitions fold, and take their kind from their class ([#91](https://github.com/lsdocs/lsdocs-rst/pull/91))
- the lsdocs-parser-rst executable; parser-rst offers rst-linter ([#78](https://github.com/lsdocs/lsdocs-rst/pull/78))
- *(parser-rst)* descriptions for the built-in directives and roles ([#77](https://github.com/lsdocs/lsdocs-rst/pull/77))
- *(parser-rst)* fixes say whether they are safe ([#72](https://github.com/lsdocs/lsdocs-rst/pull/72))
- rst-linter, a linter whose findings carry fixes ([#70](https://github.com/lsdocs/lsdocs-rst/pull/70))
- *(parser-rst)* keep cell spans, image sizing and inline semantics ([#69](https://github.com/lsdocs/lsdocs-rst/pull/69))
- let a registered role cover a domain (py:*) ([#58](https://github.com/lsdocs/lsdocs-rst/pull/58))
- [**breaking**] explicit labels become ObjectTarget nodes ([#56](https://github.com/lsdocs/lsdocs-rst/pull/56))
- *(parser-rst)* include :parser: through host/parse, fragment requests ([#51](https://github.com/lsdocs/lsdocs-rst/pull/51))
- *(parser-rst)* [**breaking**] protocol 1.0-rc.1, source_dir from the project ([#49](https://github.com/lsdocs/lsdocs-rst/pull/49))
- *(rst)* task lists, on by default in the lsdocs plugin ([#46](https://github.com/lsdocs/lsdocs-rst/pull/46))

### Fixed

- the executable's release-check artifacts don't clash ([#81](https://github.com/lsdocs/lsdocs-rst/pull/81))
- *(rst-linter)* no blank-line findings on tables and directive arguments ([#75](https://github.com/lsdocs/lsdocs-rst/pull/75))
- *(parser-rst)* keep rst-linter.toml problems with their document ([#74](https://github.com/lsdocs/lsdocs-rst/pull/74))
- *(parser-rst)* external and indirect targets are not labels ([#60](https://github.com/lsdocs/lsdocs-rst/pull/60))
- *(parser-rst)* spans for diagnostics about included files ([#47](https://github.com/lsdocs/lsdocs-rst/pull/47))

### Other

- bump lsdocs-plugin-sdk (protocol 0.10.1) ([#87](https://github.com/lsdocs/lsdocs-rst/pull/87))
- bump lsdocs-plugin-sdk (protocol 0.10.0) ([#86](https://github.com/lsdocs/lsdocs-rst/pull/86))
- update lsdocs-protocol and lsdocs-plugin-sdk ([#85](https://github.com/lsdocs/lsdocs-rst/pull/85))
- bump lsdocs-plugin-sdk (protocol 0.9.0) ([#83](https://github.com/lsdocs/lsdocs-rst/pull/83))
- only pkg-url in the cargo-binstall metadata ([#80](https://github.com/lsdocs/lsdocs-rst/pull/80))
- [**breaking**] declare built-ins, make directive and role nodes ([#64](https://github.com/lsdocs/lsdocs-rst/pull/64))
- build on the hook API ([#61](https://github.com/lsdocs/lsdocs-rst/pull/61))

## [0.1.0](https://github.com/lsdocs/lsdocs-rst/releases/tag/lsdocs-parser-rst/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-rst/pull/3))
- binding and docutils tasks, README, AGENTS.md
- *(parser-rst)* docutils settings from docutils.conf
- *(host)* plugin settings in .config/ (Phase 13)
- *(host)* result dependencies and site/parse (Phase 12a)
- *(sphinx-addons)* syntax extensions and Sphinx's directives and roles (Phase 11)
- protocol 1.0-rc.0, finalized spec and docs site (Phase 9)
- *(parser-rst)* reStructuredText parser plugin (Phase 8e)

### Other

- *(parser-rst)* README with docutils.conf's known differences
- deny unwrap, expect and panic outside tests
