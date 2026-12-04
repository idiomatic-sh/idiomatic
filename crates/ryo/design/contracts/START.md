# Ryo crate contracts: start here

Each Ryo crate has two pages. Its `spec.md` says what the crate is: its purpose, its public contract as Rust code, its
requirements, its behaviour as scenarios, and the decisions it needed. Its `brief.md` says how to build it, step by
step. Read the specs in the order of the table below; each crate depends only on crates listed above it. A contract
comes in three kinds: **use cases** (what the crate offers), **ports** (what it needs, or implements for others) and
**factories** (the wiring an edge calls). Everything else in a crate is private.

## 1. Purpose

This page is the index of the contract set: one row per crate, in dependency order, with what the crate does, how many
decisions it carries, and links to its spec and its build brief.

## 2. Definitions

| Term | Meaning |
|---|---|
| Crate | One Rust package of Ryo, named `<layer>/<name>`; the layers are `domain`, `application`, `outbound`, `inbound`, `edges`, plus `languages` and `benchmarks`. |
| `spec.md` | What a crate is (template: `templates/spec.md`). |
| `brief.md` | How to build a crate (template: `templates/brief.md`). |
| `api.txt` | A crate's exact public listing, which the built crate must equal. |
| Edge | A program or library at the outside (`edges/sdk`, `edges/cli`) that composes the crates. |
| Decision | A question a crate's design needed answered, numbered `<crate>.<N>`: the crate's number in the table below, and `N` its row in the crate's `spec.md` section 10. |
| Build 139 | The reference build of today's engine (commit `2a207464c`); every crate must match or beat it. |

## 3. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-START-01 | Every crate MUST have a row here with its number, folder, one-line description, decision count and links. | Review against the crate folders |
| REQ-START-02 | The Decisions column MUST give the crate's decision count and how many are still open. | `python3 checks/decisions.py` rewrites the column |
| REQ-START-03 | A dropped crate MUST keep its number unused, so no later decision number moves. | `checks/decisions.py` (number 19 is unused) |

```gherkin
Feature: the Decisions column stays true
  Scenario: a crate gains a decision
    Given domain/table has 7 decisions in its spec.md section 10
    When an eighth decision is added
    And python3 checks/decisions.py runs
    Then the domain/table row reads "8 (1 open)"
```

## 4. How to read

1. Pick a crate from the table, starting at the top.
2. Open its `spec.md`: purpose and scope, then the contract (section 5), then the decisions (section 10).
3. Open its `brief.md` only to build the crate; it lists every input file and every step.
4. Open [DECISIONS.md](DECISIONS.md) to see every decision of every crate on one page.

## 5. Crates

| # | Crate | What it does | Decisions | Pages |
|---|---|---|---|---|
| 1 | `domain/table` | Says what a table is (columns, their kinds, rows, cells), in logical words only. | 19 (0 open) | [spec](domain/table/spec.md) · [brief](domain/table/brief.md) |
| 2 | `domain/tree` | Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans, parents and children, and the one-pass writer a language's parser fills it with. | 12 (0 open) | [spec](domain/tree/spec.md) · [brief](domain/tree/brief.md) |
| 3 | `domain/symbols` | The run's dictionary: every distinct text (a name, a string) gets one small number, and a number gives its text back. | 8 (0 open) | [spec](domain/symbols/spec.md) · [brief](domain/symbols/brief.md) |
| 4 | `domain/relations` | The catalog of tables: which relations exist (78 of them), their columns, what each column holds, and how each relation's rows come about. | 12 (0 open) | [spec](domain/relations/spec.md) · [brief](domain/relations/brief.md) |
| 5 | `domain/operators` | Says what every query operator means (its name, arguments, output columns and the code that computes it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked. | 23 (0 open) | [spec](domain/operators/spec.md) · [brief](domain/operators/brief.md) |
| 6 | `domain/ryoql` | Reads RyoQL, the language rules are written in: turns query text into a checked program, or a refusal a person can read with its place in the text. | 14 (0 open) | [spec](domain/ryoql/spec.md) · [brief](domain/ryoql/brief.md) |
| 7 | `domain/plan` | When rules load, turns every rule program of the request into one plan of shared steps, and decides up front what that plan needs: which steps run per file, what crosses between files, and which kind words are unknown. | 16 (0 open) | [spec](domain/plan/spec.md) · [brief](domain/plan/brief.md) |
| 8 | `domain/programs` | Takes a lint call's rules as text, prepares them once before the first file (parsed, lowered, merged into one plan, bound to kernels), and hands every worker the same frozen, read-only set. | 15 (0 open) | [spec](domain/programs/spec.md) · [brief](domain/programs/brief.md) |
| 9 | `application/screen` | Before a file's rules run, decides for each one whether it can find anything in that file: no (skip it), maybe (run it), only through inputs carried from other files, or "exactly these nodes" (no run needed). | 15 (0 open) | [spec](application/screen/spec.md) · [brief](application/screen/brief.md) |
| 10 | `application/execute` | Takes one source file and the rules already prepared for it, runs the rules that could match, and hands back that file's findings in one go. | 32 (0 open) | [spec](application/execute/spec.md) · [brief](application/execute/brief.md) |
| 11 | `application/project` | Runs the rules that look across files. | 24 (0 open) | [spec](application/project/spec.md) · [brief](application/project/brief.md) |
| 12 | `outbound/language` | The contract every language (python, go, rust and the other six) implements: recognise a file, walk it into a tree, fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is. | 20 (0 open) | [spec](outbound/language/spec.md) · [brief](outbound/language/brief.md) |
| 13 | `outbound/store` | Owns the tables during a run: how their cells sit in memory, where that memory comes from and where it goes back to. | 19 (0 open) | [spec](outbound/store/spec.md) · [brief](outbound/store/brief.md) |
| 14 | `outbound/cache` | Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them instead of checking unchanged files again. | 15 (0 open) | [spec](outbound/cache/spec.md) · [brief](outbound/cache/brief.md) |
| 15 | `outbound/corpus` | Owns the files a request covers, as the disk or the caller has them: lists them, reads one, says whether a path is there, and picks which of them a rule's path globs name. | 13 (0 open) | [spec](outbound/corpus/spec.md) · [brief](outbound/corpus/brief.md) |
| 16 | `outbound/scheduler` | Runs a set of numbered jobs on a fixed number of worker threads. | 9 (0 open) | [spec](outbound/scheduler/spec.md) · [brief](outbound/scheduler/brief.md) |
| 17 | `inbound/lint` | Takes a list of lint requests (rules plus the files to check), runs them all as one job, and hands back one report, or one refusal, per request, in the order they were asked. | 16 (0 open) | [spec](inbound/lint/spec.md) · [brief](inbound/lint/brief.md) |
| 18 | `inbound/validate` | Takes one RyoQL query and says whether it is valid against ryo's relations, the host's relations and the linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps). | 9 (0 open) | [spec](inbound/validate/spec.md) · [brief](inbound/validate/brief.md) |
| 20 | `edges/sdk` | The library a user of Ryo calls (Tastemaker, the benchmarks). | 17 (0 open) | [spec](edges/sdk/spec.md) · [brief](edges/sdk/brief.md) |
| 21 | `edges/cli` | The `ryo` program. | 17 (0 open) | [spec](edges/cli/spec.md) · [brief](edges/cli/brief.md) |
| 22 | `languages` | One crate per language (python, typescript, rust, go, html, css, markdown, json, toml). | 12 (0 open) | [spec](languages/spec.md) · [brief](languages/brief.md) |
| 23 | `benchmarks` | Measures Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm figures of every cell in the plan's bar table. | 14 (0 open) | [spec](benchmarks/spec.md) · [brief](benchmarks/brief.md) |
| 24 | `domain/measure` | The measuring kit every service is handed through `new`: one trait, `Instruments`, with one slot per tool (clock, allocations, counts, trace, instructions, samples, heap, hardware, run counters), and `InstrumentsOff`, every slot switched off. The product and gate images run with every slot off except build 139's run counters. | 12 (0 open) | [spec](domain/measure/spec.md) · [brief](domain/measure/brief.md) |
| 25 | `outbound/profile` | Every real measuring tool, each one an adapter of `Instruments`, plus `InstrumentsOnAdapter` (hardware, trace, counts, run counters and clock). An edge measures by passing one to `new`; no default build links this crate. | 11 (0 open) | [spec](outbound/profile/spec.md) · [brief](outbound/profile/brief.md) |

Number 19 (`inbound/describe`) was dropped and stays unused.

## 6. Further reading

| Page | What it holds |
|---|---|
| [DECISIONS.md](DECISIONS.md) | Every decision on one page, with its state |
| [BUILD.md](BUILD.md) | How the whole build runs: stubs, order, integration, gate |
| [upgrades.md](upgrades.md) | The seven measured speed upgrades each named crate is built with, their targets and what is not settled |
| [PATTERN.md](PATTERN.md) | The one pattern every crate follows, including the injection rule |
| [REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md) | Every pass/fail check a crate is reviewed against |
| [templates/spec.md](templates/spec.md), [templates/brief.md](templates/brief.md) | The two templates every crate's pages follow |
| [tm-entries.md](tm-entries.md) | The Tastemaker rules that reach Ryo, the drafts' violations, and every entry the new tree needs |
| [gate-outcome.md](gate-outcome.md) | The gate against build 139, and the measurements still open (section 8.9) |
| [checks/stub-workspace.py](checks/stub-workspace.py) | Compiles every contract together as stubs |
