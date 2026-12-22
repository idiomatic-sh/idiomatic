## 0.3.1

Upgrade embedded Ryo engine and language adapters to 0.4.0 (P1 register VM, P2 lazy tokens across all 9 languages, and Wave 1 pipeline monomorphization collapse).

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.2.0...idiomatic-sh-tastemaker-v0.3.0) - 2026-12-20

### Features

- *(tastemaker)* migrate to ryo 0.3.4 static `LanguageBundle` SDK surface, persistent `PROG3` plan cache, and whole-scope `findings.bin` cache reuse

## [0.2.0](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.12...idiomatic-sh-tastemaker-v0.2.0) - 2026-12-18

### Features

- *(tastemaker)* [**breaking**] make tastemaker-ignore[rule]: reason the sole ignore syntax ([#1191](https://github.com/idiomatic-sh/idiomatic/pull/1191))

## [0.1.12](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.11...idiomatic-sh-tastemaker-v0.1.12) - 2026-12-18

### Features

- *(tastemaker)* add repeatable --rule filter to tm check ([#1189](https://github.com/idiomatic-sh/idiomatic/pull/1189))

## [0.1.11](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.10...idiomatic-sh-tastemaker-v0.1.11) - 2026-12-17

### Bug fixes

- *(tastemaker)* make check.store portable across worktrees and document cache reuse ([#1172](https://github.com/idiomatic-sh/idiomatic/pull/1172))

## [0.1.10](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.9...idiomatic-sh-tastemaker-v0.1.10) - 2026-12-17

### Bug fixes

- *(tastemaker)* reuse scoped reports and recheck affected inputs after edits ([#1133](https://github.com/idiomatic-sh/idiomatic/pull/1133))

## [0.1.9](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.8...idiomatic-sh-tastemaker-v0.1.9) - 2026-12-16

### Bug fixes

- *(tastemaker)* reject leftover scaffold instructions and scope ignores by rule ([#1127](https://github.com/idiomatic-sh/idiomatic/pull/1127))

## [0.1.8](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.7...idiomatic-sh-tastemaker-v0.1.8) - 2026-12-15

### Bug fixes

- *(tastemaker)* refresh cross-file findings and preserve syntax tree joins ([#944](https://github.com/idiomatic-sh/idiomatic/pull/944))

## [0.1.7](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.6...idiomatic-sh-tastemaker-v0.1.7) - 2026-12-14

### Bug fixes

- *(tastemaker)* scaffold explicitly selected child specs in one command ([#854](https://github.com/idiomatic-sh/idiomatic/pull/854))
- *(tastemaker)* skip caching reports when files change during analysis ([#889](https://github.com/idiomatic-sh/idiomatic/pull/889))

## [0.1.6](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.5...idiomatic-sh-tastemaker-v0.1.6) - 2026-12-13

### Bug fixes

- Check failed package listings using native path components ([#811](https://github.com/idiomatic-sh/idiomatic/pull/811)).
- Restore fresh installs with Serde 1.0.230 and the Ryo 0.2.1 providers ([#813](https://github.com/idiomatic-sh/idiomatic/pull/813)).

## [0.1.5](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.4...idiomatic-sh-tastemaker-v0.1.5) - 2026-12-13

### Bug fixes

- *(tastemaker)* reject competing scaffold outputs before writing ([#809](https://github.com/idiomatic-sh/idiomatic/pull/809))
- *(tastemaker)* address remaining M7 audit findings across reporting, analysis, templates, matcher, packages, scaffold, and ports ([#173](https://github.com/idiomatic-sh/idiomatic/pull/173))
- *(tastemaker)* harden security boundaries and port contracts (H10, M1, M2) ([#170](https://github.com/idiomatic-sh/idiomatic/pull/170))

### Refactoring

- move public product workspaces under projects ([#97](https://github.com/idiomatic-sh/idiomatic/pull/97))

### CI

- overhaul PR gate with asymptote 0.2.0, hexagonal CI, and tm 0.1.4 compatibility ([#123](https://github.com/idiomatic-sh/idiomatic/pull/123))

## [0.1.4](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-tastemaker-v0.1.3...idiomatic-sh-tastemaker-v0.1.4) - 2026-11-19

### Features

- *(ryo)* 0.2.0 — fused engine, streaming, and Ruff/oxlint/clippy parity ([#49](https://github.com/idiomatic-sh/idiomatic/pull/49))

### Bug fixes

- *(tastemaker)* the commands bench copies the role package and every workspace lock its proofs need ([#48](https://github.com/idiomatic-sh/idiomatic/pull/48))
