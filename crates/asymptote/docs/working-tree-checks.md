# Before committing, check my current code against my last commit

This design completes the development workflow for Asymptote 0.2.0. “My last commit” means the current branch’s `HEAD`. In this mode, run a check once if its target matches at least one path that differs on disk from that commit.

## Choose the workload and the paths

The project defines its groups. For example, `edit` can run a fast lint after a save, `commit` can run Clippy and the crate’s unit tests, and `ci` can run slower integration tests and performance checks. A check can belong to several groups. Choose the group for the work you want, then choose which paths select its checks.

| When | Example invocation | Paths used to select checks |
| --- | --- | --- |
| After saving a file | `asymptote check --groups edit --files crates/table/src/lookup.rs` | **Added by this design.** Only the paths the editor supplies. Other dirty files wait for their own save or a working-tree check. |
| Before staging or committing | `asymptote check --groups commit --working-tree` | **Added by this design.** Files on disk that differ from the current branch’s `HEAD`, including staged edits still present on disk. |
| After staging | `asymptote check --groups commit --staged` | **Added by this design.** Paths changed in the index relative to `HEAD`. Run the selected checks on the contents about to be committed. |
| On a pull request | `asymptote check --groups ci --since origin/main` | **Already implemented in the 0.2.0 stack.** Committed changes from the merge base with the PR’s base branch to `HEAD`. |
| Run the full workload | `asymptote check --groups ci` | **Already implemented in the 0.2.0 stack.** Every check in the chosen group, even on a clean tree. |

The three selectors added here run a check once when its declared target matches any selected path. A check without a target stays idle in these modes. The 0.2 `--since` mode runs untargeted checks in the chosen group.

In the preceding implementation layer, `asymptote check --hook pre-commit` gets its groups from `[hooks]` and selects targets from staged paths. Its commands still read the working tree. For the 0.2.0 release, staged checks must read the full index snapshot, including when the hook invokes them. [0.2 target selection](https://github.com/idiomatic-sh/idiomatic/pull/90)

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
