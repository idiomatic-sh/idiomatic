# Changelog

## [0.2.0] - 2026-12-06

### Breaking changes

- Declare one or more tool memberships with `groups = ["lint", "test"]`. A tool matching several requested groups runs once.
- Write each tool's literal `run` and `fix` arguments in its own declaration. The runner rejects `inputs` and executes every
  selected command on each check.

### Features

- An optional manifest-relative `target` Git glob selects a tool for committed changes with `--since` and staged changes
  with the pre-commit hook. Tools without a target remain eligible in every check of their groups.

## [0.1.3] - 2026-11-16

### Features

- A `bmf` tool holds each of its measures to its best with a tolerance: `tolerance-percent` names each measure and the whole
  percent a run may rise over its best before it fails. A measure the table does not name is held to its best exactly.

### Fixes

- `up` honours the tolerance, and a tool's measures are judged and recorded with one best each.
