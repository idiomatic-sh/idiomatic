# Changelog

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
