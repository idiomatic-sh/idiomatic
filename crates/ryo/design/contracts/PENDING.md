# What the owner still decides

## 1. Purpose

Records the fourteen cross-crate picks put to the owner, their outcome, and what remains before building starts.

## 2. Scope

| In | Out |
|---|---|
| The fourteen cross-crate picks and the steps left for the owner | Each crate's own decisions (DECISIONS.md) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Pick | The recommended answer to a question; accepted by the owner ("sure whatever those look fine"). |
| Test kit | The test helpers a language crate uses to check what it fills (`outbound/language` fixtures). |
| Noise floor | The run-to-run spread under which a difference in a bar cell does not count. |
| Build 139 | The reference build of today's engine, commit `2a207464c`; the trunk is frozen at it. |

## 4. Requirements

| Id | Requirement | Verified by |
|---|---|---|
| REQ-PEND-1 | Every pick below MUST be applied on the sheets, summaries, work orders and listings. | DECISIONS.md shows 0 open; reconcile.md section 5 |
| REQ-PEND-2 | The test kit MUST NOT hold cells copied out of a table; it MUST write through `ryo_table`'s fixture `CountingStore` and read back through `TableRead`. | `no-cell-copies` rule; `outbound/language` api.txt has no `CollectedWord`, `CollectedRow`, `Collect::rows`, `Collect::count` or `words` list |
| REQ-PEND-3 | No store getter MAY be exempt from injection: `FileBuffers::store` MUST be `pub(crate)`. | `python3 checks/check-di.py` |

## 5. Picks and outcomes

All fourteen are accepted and applied.

| # | Crate | Question | Outcome |
|---|---|---|---|
| 1 | PATTERN.md | Within one call, may the dictionary and the writers be lent to a callee? | Yes, lent within the call, never kept. The store gets no such exemption: it is injected ("that should be DI'd in"); `FileBuffers::store` is `pub(crate)` and the buffers do the store's work (operators decision 5.10). |
| 2 | all | Oversized moved files | Split into crate-private concepts. |
| 3 | review checklist A2 | One method per use case? | Several methods per use case are allowed; A2 says so. |
| 4 | project / store | Where the cross-file population cells live | In the store. |
| 5 | cache | Who declares keeps / read / keep | The cache declares one port; lint uses it directly. |
| 6 | store | The word-map call | Kept as the store's one call. |
| 7 | benchmarks / sdk | Profile lines | `lint` answers its reports only; the SDK prints the measuring kit's METER rows (`domain/measure`). There is no profile ledger. |
| 8 | symbols | Layout | One buffer. |
| 9 | lint | Rows / columns words in its listing | Kept: they are lint's report words. |
| 10 | sdk / cli | Entry form | SDK plain functions; `languages.rs` folded into `linter`; cli spec 0.14.0. |
| 11 | tests | The test kit | No exception: every kit type is named ("more types should make you move faster") and the kit holds no cells ("no exceptcion"); see REQ-PEND-2. Applied on `outbound/language` (api.txt, sheet decision 11, summary, moves, tests, brief), `languages` (sheet 5v, python `file_rows_test.rs` moves and tests rows) and tm-entries.md 6a. |
| 12 | benchmarks | Profile adapter | As main has it. |
| 13 | gate | Noise floor from the full spread of three passes, or from the medians | Medians. |
| 14 | programs / lint | Check requests once, not twice ("one admission") | A later perf iteration, not in the contracts; start-up held at build 139. |

```gherkin
Feature: the test kit holds no cells
  Scenario: a language test checks what it filled
    Given a language fills a relation through ryo_table's fixture CountingStore
    When the test reads the rows back
    Then it reads them through TableRead
    And no kit type holds a cell word copied out of a table
```

## 6. What remains

1. The owner audits every crate's `summary.md`.
2. The owner lifts the freeze on build 139.
3. Building starts in the order BUILD.md gives.
