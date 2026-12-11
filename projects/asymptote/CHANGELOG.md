# Changelog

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
