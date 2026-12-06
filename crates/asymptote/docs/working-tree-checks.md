# Before committing, check my current code against my last commit

Proposed Asymptote behavior. “My last commit” means the current branch’s `HEAD`. In this mode, run a check once if its target matches at least one path that differs on disk from that commit.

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
