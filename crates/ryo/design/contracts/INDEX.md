# Index of the contract sheets

## 1. Purpose

Lists every crate's contract sheet in dependency order, with the size of its public listing and its status, and points to
the pages that support the sheets.

## 2. Scope

| In | Out |
|---|---|
| One row per sheet; the checks that hold over all sheets; the supporting pages | The crates' decisions (START.md and DECISIONS.md count and list them) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Sheet | A crate's `sheet.md`: its full contract for builders. |
| Listing lines | Non-blank, non-comment lines of `api.txt` above the `# NO LONGER PUBLIC` marker (trait members and enum variants count as lines). |
| Uses table contract | The sheet names a type of the `domain/table` contract, whose cost is measured at the gate (DECISIONS.md 1.3). |
| Build 139 | The reference build of today's engine, commit `2a207464c`. |
| Audit | The owner's reading of a crate's `summary.md`, after which the crate may be built. |

## 4. Requirements

| Id | Requirement | Verified by |
|---|---|---|
| REQ-INDEX-1 | Every signature quoted in a sheet or `api.txt` MUST match its cited source line. | `python3 checks/check-quotes.py`: 1,684 quotes, 0 failures |
| REQ-INDEX-2 | The sheets' `IMPORTS:` lines MUST form an acyclic graph that follows the layer rules. | `python3 checks/check-graph.py`: 23 sheets, 0 failures |
| REQ-INDEX-3 | Every type MUST be defined by exactly one sheet. | `python3 checks/check-types.py`: 893 types, 0 defined twice |
| REQ-INDEX-4 | Every trait declaration at main (`f4ae3bd802`) and build 139 MUST have a sheet and a fate in `ledger.tsv`. | `python3 checks/check-ledger.py`: 305 declarations (161 main, 144 build 139), 0 failures; 13 rows still read "to confirm" |

```gherkin
Feature: the sheet checks
  Scenario: a quote drifts from its source
    Given a sheet quotes a signature as "@2a207464c:<path>:<line>"
    When that line at 2a207464c differs from the quote
    Then python3 checks/check-quotes.py prints the sheet, the line and the mismatch
    And exits non-zero
```

## 5. Sheets

| Sheet | Owns | Listing lines | Uses table contract | Status |
|---|---|---|---|---|
| `domain/measure` | The measuring kit every service is handed through `new`: the one trait `Instruments` (clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters), `InstrumentsOff`, and the test doubles under `fixtures`; imports nothing ([profiling.md](profiling.md)). | 84 |  | awaiting audit |
| `domain/table` | What a table is, in logical words only: its columns, their kinds, its rows and its cells. Cell layout belongs to the store. | 93 | yes | awaiting audit |
| `domain/tree` | The syntax tree of one file: nodes and tokens in pre-order, their kinds, fields, spans, parents and children, the properties and decoded texts a parser records, its diagnostics, its embedded segments, and the one-pass writer. | 198 |  | awaiting audit |
| `domain/symbols` | The run's text dictionary: each distinct text gets one dense number, and a number gives its text back. | 39 |  | awaiting audit |
| `domain/relations` | The catalog of tables: which relations exist, their columns, what each column holds, and where each relation's rows come from. | 401 | yes | awaiting audit |
| `domain/operators` | What each query operator means: its name, typed arguments, output columns, what it needs of its inputs, and the kernel that computes it. | 396 | yes | awaiting audit |
| `domain/ryoql` | RyoQL text in, checked query out: the syntax, the parse and the typed checks, with refusals a person can read. | 210 |  | awaiting audit |
| `domain/plan` | A request's checked rule programs lowered to one plan of shared steps, and what that plan decides before the first file is read. | 152 |  | awaiting audit |
| `domain/programs` | A request's rules prepared to run: made once before the first file, frozen, and read by every worker. | 110 |  | awaiting audit |
| `application/screen` | Which of a file's programs can produce a row in that file, decided before they run: no, maybe, only from carried inputs, or exactly these nodes. | 102 | yes | awaiting audit |
| `application/execute` | Running a request's prepared programs over one file, and handing that file's answers up once. | 85 | yes | awaiting audit |
| `application/project` | The cross-file phase: the facts that span files, held until their last reader, and the rules that read them. | 69 | yes | awaiting audit |
| `outbound/language` | The contract a language implements: recognise a file, walk it into the tree, fill its relations when asked, and read a repository's manifests. | 875 | yes | awaiting audit |
| `outbound/store` | The tables during a run: how their cells are laid out in memory, where that memory comes from and where it goes back to. | 104 | yes | awaiting audit |
| `outbound/cache` | What a run keeps for the next: records under keys, read once and kept once per lint call. | 59 |  | awaiting audit |
| `outbound/corpus` | The files a request covers, as the disk or the caller has them: list, read, test a path, and choose by a rule's globs. | 66 |  | awaiting audit |
| `outbound/scheduler` | Running a set of numbered jobs on workers; the worker count is decided once at the edge. | 43 |  | awaiting audit |
| `outbound/profile` | Ten adapters of `ryo_measure::Instruments`, one per tool plus `InstrumentsOnAdapter`; an edge measures by passing one to `new`; no feature flag, no default build links it. Build bead `ryo-fmx3.1.13.23.5.28`. | 18 |  | awaiting audit |
| `inbound/lint` | One lint call: a list of rule requests in, one report or refusal per request out, in request order. | 192 | yes | awaiting audit |
| `inbound/validate` | The verdict on one RyoQL query against Ryo's relations, the host's relations and the linked languages' kinds, and what a valid query uses. | 35 |  | awaiting audit |
| `inbound/describe` | Dropped; its number (19) stays unused. | - |  | dropped |
| `edges/sdk` | What a user of Ryo calls, and the composition behind it: the SDK builds every port and use case once and hands them down. | 116 | yes | awaiting audit |
| `edges/cli` | One `ryo` command line turned into one call of an inbound use case, its answer printed in the chosen format. | 5 | yes | awaiting audit |
| `languages` | One crate per language: how its files are recognised, parsed, walked into the tree and filled into the catalog's relations. | 63 | yes | awaiting audit |
| `benchmarks` | The measurement of Ryo: the linter benchmarks (Python against Ruff, TypeScript against Oxlint, Rust against Clippy), their rule packs and case suites, and the shared harness. | - |  | awaiting audit |

## 6. Supporting pages

| Page | What it holds |
|---|---|
| [system-review.md](system-review.md) | The cross-sheet contradictions settled once each (table, the programs' input map, the operators' accessors, renames) |
| [profiling.md](profiling.md) | Every measure, the measuring kit design, the source of review checklist section N (`checks/profiling.py`) |
| [PLAN.md](PLAN.md) | The rebuild plan |
| [perf-gains.tsv](perf-gains.tsv) | 57 measured performance changes |
| [ledger.tsv](ledger.tsv) | Every trait declaration and its fate |
| [shared-vocabulary.md](shared-vocabulary.md) | Words shared across crates |
| [review.md](review.md) | The sheet review |
| [domain/table/spike.md](domain/table/spike.md) | The table spike |
| [mechanisms.md](mechanisms.md) | Every mechanism the drafts changed against build 139, and its fate |
| [gate-nocopy.md](gate-nocopy.md) | The gate that hot data stays in the store |
| [gate-outcome.md](gate-outcome.md) | Every bar cell: build 139, best measured, noise floor, the rule "no cell worse than build 139 beyond noise", the expected figures |
