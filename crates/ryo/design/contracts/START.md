# Ryo crate contracts: start here

Each Ryo crate has one page, its `summary.md`. Read the pages in the order of the table below; each crate only depends on
crates listed above it. A page says what the crate does, its public API, the promises it makes, how each promise is
checked, and the decisions it needed. The public API comes in three kinds: **use cases** (what the crate offers),
**ports** (what it needs, or implements for others) and **factories** (the wiring an edge calls, not a contract).
Everything else in a crate is private.

## 1. Purpose

This page is the entry point to the contract set: it lists every crate, says what each one does and how many decisions it
carries, and links to its page.

## 2. Scope

| In | Out |
|---|---|
| The crate list, in dependency order, with a one-line description each | The full contract of a crate (its `sheet.md` and `api.txt`, written for builders) |
| The count of decisions per crate and how many are open | The decisions themselves (see [DECISIONS.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/DECISIONS.md)) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Crate | One Rust package of Ryo, named `<layer>/<name>`; the layers are `domain`, `application`, `outbound`, `inbound`, `edges`, plus `languages` and `benchmarks`. |
| `summary.md` | A crate's one-page description, for the owner deciding. |
| `sheet.md`, `api.txt` | A crate's full contract and its exact public listing, for builders. |
| Use case | A contract the crate offers to callers. |
| Port | A contract the crate needs from another crate, or implements for one. |
| Factory | The code an edge calls to build a crate's services; wiring, not a contract. |
| Edge | A program or library at the outside (`edges/sdk`, `edges/cli`) that composes the crates. |
| Decision | A question a crate's design needed answered, numbered `<crate>.<N>` (crate number from the table, `N` from the crate's list). |
| Build 139 | The reference build of today's engine (commit `2a207464c`); every crate must match or beat it. |

## 4. Requirements

| Id | Requirement | Verified by |
|---|---|---|
| REQ-START-1 | Every crate MUST have a row here with its number, folder, one-line description, decision count and page link. | Review against the crate folders |
| REQ-START-2 | The Decisions column MUST equal the crate's decision count and its number still open. | `python3 checks/decisions.py` rewrites the column |
| REQ-START-3 | A dropped crate MUST keep its number unused, so no later decision number moves. | `checks/decisions.py` (number 19, `inbound/describe`, is unused) |

```gherkin
Feature: the Decisions column stays true
  Scenario: a crate's summary gains a decision
    Given domain/table has 7 decisions in its sheet section 10 and summary
    When an eighth decision is added to both
    And python3 checks/decisions.py runs
    Then the domain/table row reads "8 (1 open)"
```

## 5. How to read

1. Pick a crate from the table, starting at the top.
2. Open its summary page; read "What it does" and the public API.
3. Read "Your decisions": each entry states the question, the pick, and its state.
4. Open the crate's `sheet.md` or `api.txt` only to build or review the crate.

## 6. Crates

| # | Crate | What it does | Decisions | Page |
|---|---|---|---|---|
| 1 | `domain/table` | Says what a table is (columns, their kinds, rows, cells), in logical words only. | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/table/summary.md) |
| 2 | `domain/tree` | Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans, parents and children, and the one-pass writer a language's parser fills it with. | 6 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/tree/summary.md) |
| 3 | `domain/symbols` | The run's dictionary: every distinct text (a name, a string) gets one small number, and a number gives its text back. | 6 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/symbols/summary.md) |
| 4 | `domain/relations` | The catalog of tables: which relations exist (78 of them), their columns, what each column holds, and how each relation's rows come about. | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/relations/summary.md) |
| 5 | `domain/operators` | Says what every query operator means (its name, arguments, output columns and the code that computes it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked. | 10 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/operators/summary.md) |
| 6 | `domain/ryoql` | Reads RyoQL, the language rules are written in: turns query text into a checked program, or a refusal a person can read with its place in the text. | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/ryoql/summary.md) |
| 7 | `domain/plan` | When rules load, turns every rule program of the request into one plan of shared steps, and decides up front what that plan needs: which steps run per file, what crosses between files, and which kind words are unknown. | 8 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/plan/summary.md) |
| 8 | `domain/programs` | Takes a lint call's rules as text, prepares them once before the first file (parsed, lowered, merged into one plan, bound to kernels), and hands every worker the same frozen, read-only set. | 10 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/programs/summary.md) |
| 9 | `application/screen` | Before a file's rules run, decides for each one whether it can find anything in that file: no (skip it), maybe (run it), only through inputs carried from other files, or "exactly these nodes" (no run needed). | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/application/screen/summary.md) |
| 10 | `application/execute` | Takes one source file and the rules already prepared for it, runs the rules that could match, and hands back that file's findings in one go. | 14 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/application/execute/summary.md) |
| 11 | `application/project` | Runs the rules that look across files. | 11 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/application/project/summary.md) |
| 12 | `outbound/language` | The contract every language (python, go, rust and the other six) implements: recognise a file, walk it into a tree, fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is. | 11 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/language/summary.md) |
| 13 | `outbound/store` | Owns the tables during a run: how their cells sit in memory, where that memory comes from and where it goes back to. | 8 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/store/summary.md) |
| 14 | `outbound/cache` | Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them instead of checking unchanged files again. | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/cache/summary.md) |
| 15 | `outbound/corpus` | Owns the files a request covers, as the disk or the caller has them: lists them, reads one, says whether a path is there, and picks which of them a rule's path globs name. | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/corpus/summary.md) |
| 16 | `outbound/scheduler` | Runs a set of numbered jobs on a fixed number of worker threads. | 7 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/scheduler/summary.md) |
| 17 | `inbound/lint` | Takes a list of lint requests (rules plus the files to check), runs them all as one job, and hands back one report, or one refusal, per request, in the order they were asked. | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/inbound/lint/summary.md) |
| 18 | `inbound/validate` | Takes one RyoQL query and says whether it is valid against ryo's relations, the host's relations and the linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps). | 6 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/inbound/validate/summary.md) |
| 20 | `edges/sdk` | The library a user of Ryo calls (Tastemaker, the benchmarks). | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/edges/sdk/summary.md) |
| 21 | `edges/cli` | The `ryo` program. | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/edges/cli/summary.md) |
| 22 | `languages` | One crate per language (python, typescript, rust, go, html, css, markdown, json, toml). | 5 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/languages/summary.md) |
| 23 | `benchmarks` | Measures Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm figures of every cell in the plan's bar table. | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/benchmarks/summary.md) |
| 24 | `domain/measure` | The measuring kit every service is handed through `new`: one trait, `Instruments`, with one slot per tool (clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters), and `InstrumentsOff`, every slot switched off. The product and gate images run with every slot off except build 139's run counters. | 9 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/measure/summary.md) |
| 25 | `outbound/profile` | Every real measuring tool, each one an adapter of `Instruments`, plus `InstrumentsOnAdapter` (all tools at once). An edge measures by passing one to `new`; no default build links this crate. | 2 (0 open) | [summary](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/outbound/profile/summary.md) |

Number 19 (`inbound/describe`) was dropped and stays unused.

## 7. Further reading

| Page | What it holds |
|---|---|
| [DECISIONS.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/DECISIONS.md) | Every decision on one page, with its state |
| [PATTERN.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/PATTERN.md) | The one pattern every crate follows, including the injection rule |
| [reconcile.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/reconcile.md) | Every place one crate needs another, and its state |
| [system-review.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/system-review.md) | The four system-wide decisions |
| [prior-art.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/prior-art.md) | How Ruff, rust-analyzer and Oxc solve the same problems |
| [domain/table/spike-c.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/domain/table/spike-c.md) | The measured table design (variant C) |
| [stub-compile.md](https://github.com/idiomatic-sh/idiomatic/blob/claude/ryo-contract-sheets/crates/ryo/design/contracts/stub-compile.md) | All contracts compiled together as stubs |
