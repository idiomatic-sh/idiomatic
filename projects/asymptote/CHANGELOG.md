# Changelog

## [0.2.9](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.8...idiomatic-sh-asymptote-v0.2.9) - 2027-01-02

### Features

- *(asymptote)* support recursive/nested workspace `members` across arbitrary directory depths with deterministic sorted traversal, canonical-path cycle/duplicate deduplication, and topmost-only `[hooks]` and `asymptote` pin enforcement ([#1281](https://github.com/idiomatic-sh/idiomatic/pull/1281))

## [0.2.8](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.7...idiomatic-sh-asymptote-v0.2.8) - 2026-12-20

### Bug Fixes

- *(asymptote)* wrap `ToolsPort::run_batch` return in nominal `Completions` and fix macOS jemalloc release config ([#1208](https://github.com/idiomatic-sh/idiomatic/pull/1208))

## [0.2.7](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.6...idiomatic-sh-asymptote-v0.2.7) - 2026-12-19

### Features

- *(asymptote)* configurable parallel tool execution and live non-TTY progress ([#1202](https://github.com/idiomatic-sh/idiomatic/pull/1202))

## [0.2.6](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.5...idiomatic-sh-asymptote-v0.2.6) - 2026-12-18

### Refactoring

- *(asymptote)* unify check_store into single canonical postcard schema ([#1192](https://github.com/idiomatic-sh/idiomatic/pull/1192))

## [0.2.5](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.4...idiomatic-sh-asymptote-v0.2.5) - 2026-12-17

### Features

- *(asymptote)* detect shifted line fingerprints and hint remediation in check output ([#1175](https://github.com/idiomatic-sh/idiomatic/pull/1175))

## [0.2.4](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.3...idiomatic-sh-asymptote-v0.2.4) - 2026-12-13

### Bug fixes

- *(asymptote)* show both diagnostic streams when exit-status checks fail ([#578](https://github.com/idiomatic-sh/idiomatic/pull/578))

## [0.2.3](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.2...idiomatic-sh-asymptote-v0.2.3) - 2026-12-12

### Features

- *(asymptote)* add deterministic dhat BMF memory-allocation gate ([#164](https://github.com/idiomatic-sh/idiomatic/pull/164))

### Bug fixes

- *(asymptote)* polish --root hints, --plan summary footer, and perf-only output ([#166](https://github.com/idiomatic-sh/idiomatic/pull/166))
- *(asymptote)* harden matching cache, manifest members containment, and git hooks (M8) ([#172](https://github.com/idiomatic-sh/idiomatic/pull/172))
- *(asymptote)* unify sources root containment, single target query, tools contract, and capped pipe drain ([#171](https://github.com/idiomatic-sh/idiomatic/pull/171))

## [0.2.2](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.1...idiomatic-sh-asymptote-v0.2.2) - 2026-12-11

### Features

- *(asymptote)* add uniform --tool and --plan flags across check, up, and down ([#158](https://github.com/idiomatic-sh/idiomatic/pull/158))
- *(asymptote)* add higher-is-better BMF measure direction ([#155](https://github.com/idiomatic-sh/idiomatic/pull/155))
- *(asymptote)* add BMF delta/tolerance display and --format github annotations ([#153](https://github.com/idiomatic-sh/idiomatic/pull/153))
- *(asymptote)* add fail-on-any junit structured test output format ([#148](https://github.com/idiomatic-sh/idiomatic/pull/148))

### Bug fixes

- *(asymptote)* fall back to stdout when failing exit-code tool has empty stderr ([#147](https://github.com/idiomatic-sh/idiomatic/pull/147))

## [0.2.1](https://github.com/idiomatic-sh/idiomatic/compare/idiomatic-sh-asymptote-v0.2.0...idiomatic-sh-asymptote-v0.2.1) - 2026-12-11

### Bug fixes

- *(asymptote)* harden --diff lock change detection and clean up hexagonal boundaries ([#137](https://github.com/idiomatic-sh/idiomatic/pull/137))
- *(asymptote)* judge --diff checks against working-tree lockfiles and trigger on lock changes ([#125](https://github.com/idiomatic-sh/idiomatic/pull/125))

### Refactoring

- move public product workspaces under projects ([#97](https://github.com/idiomatic-sh/idiomatic/pull/97))

## [0.2.0] - 2026-12-06

### Breaking changes

- Declare one or more tool memberships with `groups = ["lint", "test"]`. A tool matching several requested groups runs once.
- Write each tool's literal `run` and `fix` arguments in its own declaration. The runner rejects `inputs` and executes every
  selected command on each check.

### Features

- Select matching tools by passing filenames or quoted Git globs to `check`. Use `--diff working-tree` for
  on-disk edits, `--diff staged` to execute against the index, and `--diff <rev>` for a committed comparison.
  The mapped pre-commit hook also checks staged bytes. Plain `check` runs every declared tool.

## [0.1.3] - 2026-11-16

### Features

- A `bmf` tool holds each of its measures to its best with a tolerance: `tolerance-percent` names each measure and the whole
  percent a run may rise over its best before it fails. A measure the table does not name is held to its best exactly.

### Fixes

- `up` honours the tolerance, and a tool's measures are judged and recorded with one best each.
