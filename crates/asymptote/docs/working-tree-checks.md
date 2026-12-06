# Before committing, check my current code against my last commit

This design completes the development workflow for Asymptote 0.2.0. “My last commit” means the current branch’s `HEAD`. In this mode, run a check once if its target matches at least one path that differs on disk from that commit.

## Choose the workload and the paths

A project can group its checks by workload. For example, `edit` can run a fast lint after a save, `commit` can run Clippy and the crate’s unit tests, and `ci` can run integration tests and performance checks. The optional `--groups` filter selects a check if it belongs to any named group. Each selected check runs once.

| When | Example invocation | What runs |
| --- | --- | --- |
| After saving a file | `asymptote check crates/table/src/lookup.rs --groups edit` | Checks whose target matches the supplied path. To select several files, pass multiple paths or a quoted Git glob such as `'crates/table/src/**/*.rs'`. |
| Before staging or committing | `asymptote check --diff working-tree --groups commit` | Targeted checks for files on disk that differ from the current branch’s `HEAD`, including staged edits still present on disk. |
| After staging | `asymptote check --diff staged --groups commit` | Targeted checks for paths changed in the index relative to `HEAD`. Commands read the contents about to be committed. |
| On a pull request | `asymptote check --diff origin/main --groups ci` | Targeted checks for committed changes from the merge base with the PR’s base branch to `HEAD`, plus untargeted checks in the group. Use `--diff HEAD~1` for the latest commit alone. |
| Run the full workload | `asymptote check` | All declared checks, even on a clean tree. Add `--groups ci` to run only that workload. |

Supply positional paths or a single `--diff` selector. Positional paths, `--diff working-tree`, and `--diff staged` run a check only when its declared target matches a selected path. A revision or a full run also includes checks without a target. For `--diff <rev>`, Asymptote uses the merge base to select paths and judges findings against the accepted records from the merge base and the named revision.

`asymptote check --hook pre-commit` gets its groups from `[hooks]` and runs matching checks against the full index snapshot, preserving later edits on disk. Staged checks are read-only for the ratchet. They report the result without replacing the last working-tree report or updating a performance baseline. A staged invocation rejects `--fix` so it cannot discard a fix in a temporary checkout.

Positional paths are relative to the invoking directory, even with `--root`. A directory selects its tracked and nonignored files. A literal filename, including a tracked name with brackets that was deleted, takes precedence over wildcard expansion. Quote globs to let Git expand them. Runs selected by paths or by `--diff` leave performance records unchanged. To compare a branch named `staged` or `working-tree`, use its full ref, such as `--diff refs/heads/staged`.

The staged checkout costs time and disk proportional to the files in the index. Cargo commands in one staged check share a private target and build directory. The next staged invocation starts cold, so a staged group that compiles large dependencies can take longer than a working-tree check. Normal Cargo checks keep using the caller’s build cache. A tool that explicitly writes to an absolute destination can still write outside the checkout.
Staged tools share a temporary Git checkout and private Cargo build directories for that invocation. Hooks, untracked local dependencies, initialized submodule worktrees and sibling checkouts are outside that checkout. Tools that use executable scripts need an executable temporary directory, and path-based tool trust must cover it. Repositories using checkout filters, sparse checkout or partially fetched objects should check that the required indexed files materialize with their expected contents. A Git checkout error stops the check before a tool can report success.

## Working-tree acceptance scenarios

```gherkin
Feature: Before committing, I check my current code with Asymptote against my last commit

  Background:
    Given "test-table" targets "crates/table/**"
    And "test-symbols" targets "crates/symbols/**"
    And the local check "lint-all" has no target

  Scenario: Earlier commits on this branch do not select checks
    Given I committed a symbols edit on this branch
    And I made another commit that changed only the README
    And I have since edited "crates/table/src/lookup.rs" without staging it
    When I check my current code against my last commit
    Then "test-table" runs once
    And "test-symbols" does not run
    And "lint-all" does not run

  Scenario: Both staged and unstaged work are checked, once per matching tool
    Given I have staged an edit to "crates/table/src/lookup.rs"
    And I have an unstaged edit to "crates/table/src/schema.rs"
    And I have an unstaged edit to "crates/symbols/src/intern.rs"
    When I check my current code against my last commit
    Then "test-table" runs once
    And "test-symbols" runs once
    And "lint-all" does not run

  Scenario: A changed path matches no target
    Given my only edit since my last commit is to "README.md"
    When I check my current code against my last commit
    Then no check runs

  Scenario: A clean tree runs no checks
    Given my last commit changed "crates/table/src/lookup.rs"
    And my files on disk still match that commit
    When I check my current code against my last commit
    Then no check runs

  Scenario: A staged edit has been undone on disk
    Given I have staged an edit to "crates/table/src/lookup.rs"
    And I have restored that file on disk to its contents in HEAD without changing the index
    And all other files on disk match HEAD
    When I check my current code against my last commit
    Then no check runs
```

## Partially staged files

```gherkin
Feature: Check the contents I am about to commit

  Scenario: A later save changes a file whose earlier contents are staged
    Given the pre-commit hook selects the "commit" group
    And "test-table" belongs to "commit" and targets "crates/table/**"
    And I staged a version of "crates/table/src/lookup.rs" that passes "test-table"
    And I then saved a version on disk that fails "test-table" without staging it
    When I check the staged snapshot through the pre-commit hook
    Then "test-table" runs once against the staged contents and passes
    And my later edit remains on disk
```
