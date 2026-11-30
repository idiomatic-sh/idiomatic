# What the owner still decides: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.118 | Applying the owner's acceptance of every pick to the sheets, summaries and work orders | closed |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

Records the fourteen cross-crate picks put to the owner, their outcome, and what remains before building starts.

## 2. Scope

| In | Out |
|---|---|
| The fourteen cross-crate picks and the steps left for the owner | Each crate's own decisions (its `spec.md` section 10; DECISIONS.md) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Pick | The recommended answer to a question; all fourteen were accepted ("sure whatever those look fine"). |
| Test kit | The test helpers a language crate uses to check what it fills (`outbound/language` fixtures). |
| Noise floor | The run-to-run spread under which a difference in a bar cell does not count. |
| Build 139 | The reference build of today's engine, commit `2a207464c`; the trunk is frozen at it. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None. | None. | The owner; DECISIONS.md | n/a |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

None.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-PENDING-01 | Every pick in section 10 MUST be applied on the specs, briefs and listings. | DECISIONS.md shows 0 open; reconcile.md section 5 |
| REQ-PENDING-02 | The test kit MUST NOT hold cells copied out of a table; it MUST write through `ryo_table`'s fixture `CountingStore` and read back through `TableRead`. | Tastemaker `no-cell-copies`; `outbound/language` api.txt has no `CollectedWord`, `CollectedRow`, `Collect::rows`, `Collect::count` or `words` list |
| REQ-PENDING-03 | A store getter MUST NOT be exempt from injection: `FileBuffers::store` MUST be `pub(crate)`. | `python3 checks/check-di.py` |

## 7. Behaviour

```gherkin
Feature: the test kit holds no cells
  Scenario: a language test checks what it filled
    Given a language fills a relation through ryo_table's fixture CountingStore
    When the test reads the rows back
    Then it reads them through TableRead
    And no kit type holds a cell word copied out of a table
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| None. | | |

| Mechanism it must not change | Why |
|---|---|
| Requests checked as build 139 checks them (pick 14) | Start-up is held at build 139; checking once is a later perf iteration |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Noise floor of every bar cell (pick 13) | the medians of three passes | no cell worse than build 139 beyond the floor |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| None. | | |

Pick 1 and pick 7 set the injection and measurement rules recorded in PATTERN.md 6.7 and 6.9.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Within one call, may the dictionary and the writers be lent to a callee? (PATTERN.md) | Yes, lent within the call, never kept. The store is not lent: it is injected; `FileBuffers::store` is `pub(crate)` and the buffers do the store's work (operators decision 5.10). | Accepted | "that should be DI'd in" |
| 2 | Oversized moved files (all crates) | Split into crate-private concepts | Accepted | Small, scoped files |
| 3 | One method per use case? (review checklist A2) | Several methods per use case are allowed; A2 says so | Accepted | |
| 4 | Where the cross-file population cells live (project, store) | In the store | Accepted | Hot data stays in the store |
| 5 | Who declares keeps / read / keep (cache) | The cache declares one port; lint uses it directly | Accepted | |
| 6 | The word-map call (store) | Kept as the store's one call | Accepted | |
| 7 | Profile lines (benchmarks, sdk) | `lint` answers its reports only; the SDK prints the measuring adapter's METER rows; there is no profile ledger | Accepted | Measurement is an injected adapter (PATTERN.md 6.9) |
| 8 | Layout (symbols) | One buffer | Accepted | |
| 9 | Rows / columns words in lint's listing | Kept: they are lint's report words | Accepted | |
| 10 | Entry form (sdk, cli) | SDK plain functions; `languages.rs` folded into `linter`; cli spec 0.14.0 | Accepted | |
| 11 | The test kit (tests) | No exception: every kit type is named, and the kit holds no cells (REQ-PENDING-02). Applied on `outbound/language` (api.txt, decision 11, moves, tests, brief), `languages` (decision 5, python `file_rows_test.rs` moves and tests rows) and tm-entries.md 6a | Accepted | "more types should make you move faster"; "no exceptcion" |
| 12 | Profile adapter (benchmarks) | As main has it | Accepted | |
| 13 | Noise floor: from the full spread of three passes, or from the medians (gate) | Medians | Accepted | |
| 14 | Check requests once, not twice (programs, lint) | A later perf iteration, not in the contracts; start-up held at build 139 | Accepted | Move, do not redesign |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Audit every crate's `spec.md` | the owner | Building starts after the audit |
| Lift the freeze on build 139 | the owner | The trunk stays frozen until then; then the build runs as BUILD.md orders it |
