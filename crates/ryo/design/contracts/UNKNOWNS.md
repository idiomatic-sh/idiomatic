# Unknowns: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.120 | The inventory of every place the plan rests on something not established | closed |
| ryo-fmx3.1.13.23.4.121 | S1: the table contract (variant C) re-measured with the repaired gate | in progress |
| ryo-fmx3.1.13.23.4.122 | Passing tables between threads (`Tables::pack`) | closed |
| ryo-fmx3.1.13.23.4.124 | A file's answers as store tables against the packed answer rows | closed |
| ryo-fmx3.1.13.23.4.125 | S2: early stop inside a kernel | closed |
| ryo-fmx3.1.13.23.4.127 | S3: the drafted Tastemaker rules and specs run against real code | closed |
| ryo-fmx3.1.13.23.4.128 | S4: `landing-gate.sh` end to end on build 139 | closed |
| ryo-fmx3.1.13.23.4.129 | S5: the per-crate instruction split by file path | closed |
| ryo-fmx3.1.13.23.4.130 | Every test of the old code carried in a `tests.tsv` (`checks/tests-coverage.py`) | closed |
| ryo-fmx3.1.13.23.4.139 | The PM's picks on the accumulated owner questions, applied | closed |
| ryo-fmx3.1.13.23.4.171.3 | This page in the spec template | open |

## 1. Purpose

The plan must not rest on guesses ("we can't have guesses the plan needs be bulletproof up front"). This page lists
every place it rested on something not established, and how each is settled: by reading code, by a measurement, or by
the owner. What is settled by reading is written on the sheet it concerns, with its citation; what remains is a
measurement, listed here with the spike or gate that takes it.

## 2. Scope

| In | Out |
|---|---|
| The 321 unknowns found by sweeping every page and sheet of the contracts, their class, and the measurements still to take | The facts settled by reading (on each crate's sheet); the per-row audit records (git, commit `18caa5154`) |

## 3. Definitions

| Term | Meaning |
|---|---|
| READ | Settled by reading code at `f4ae3bd802` (main), `2a207464c` (build 139), `f0219b3b3` (build 133) or `d98af47df8` (the table spike), or by running an existing check. |
| MEASURE | Needs a run; each is assigned to a spike S1 to S7 (6.1). |
| OWNER | Only the owner decides (section 10). |
| FACT | Settled: the answer is written on the sheet it concerns, with a citation. |
| MOOT | The question was about a mechanism that is not built: build 139's mechanism is kept instead (`mechanisms.md`). |
| Spike | One measurement that settles a group of unknowns. |
| Build 139 | The reference build, commit `2a207464c`. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| None: this page covers every crate. | None. | The PM; every crate's sheet section 11 | n/a |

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
| REQ-UNK-01 | Every place a page or sheet rests on a guess, an assumption, an estimate or an unchecked claim MUST be listed with its class. | The sweep: every `.md`, `.txt`, `.tsv` of the folder for guess, assum*, inferr*, inference, "not checked", unproven, "not measured", "not run", likely, probably, estimat*, unverified, "to confirm", "by name", "not read", "conditional", and every sheet's section 11 |
| REQ-UNK-02 | A READ unknown MUST be settled on the sheet it concerns, with a citation at its revision. | Review |
| REQ-UNK-03 | A MEASURE unknown MUST name the spike or gate that settles it, with a bar the run's own assertions decide (no ruling). | 6.1 |
| REQ-UNK-04 | An OWNER unknown MUST become a decision of its owning sheet's section 10. | `python3 checks/decisions.py` |
| REQ-UNK-05 | Every placed `moves.tsv` row MUST be read at its source revision, its range present and its destination as stated. | `python3 checks/coverage.py` |
| REQ-UNK-06 | Every test of the old code MUST appear in a `tests.tsv` row: carried, restated, or dropped with a reason. | `python3 checks/tests-coverage.py` |

Counts by class:

| Class | At inventory | Now |
|---|---|---|
| READ | 197 | 0 open |
| MEASURE | 118 | 107 (91 only MEASURE; 16 FACT + MEASURE) |
| OWNER | 5 (7 with the later finds) | 0 open: all 7 accepted (section 10) |
| FACT | 0 | 206 |
| MOOT | 0 | 17 |
| Total | 320 | 321 |

A row settled in part ("FACT + MEASURE") counts once under FACT and once under MEASURE.

### 6.1 The spikes

| Spike | Bead | State | What it measures | Bar | Result |
|---|---|---|---|---|---|
| S1 Table contract | .121 | in progress | Variant C re-measured with the repaired gate (pinned CPUs 4-9, median of three alternating Callgrind passes, A B B A A B); the keyed antijoin reading its keys by cursor | Build 139 against itself within 0.05% instructions on fastapi and dagster; variant C +0.200% or less on both; row 18's retained answer bytes judged against build 139's own paired count; peak memory build 139 +0.5% or less; each store item +0.2% or less or attributed by crate | Pending (`domain/table/scope-table-spike-c2.md`) |
| S2 Kernel early stop | .125 | closed | Whether a kernel's early stop outside its gate pays on build 139 | An early stop counts only if removing it costs more than 0.05% instructions on a pack | In-kernel early stops do not pay; deciding a step empty from the open file alone, before inputs are made, pays (about 0.9% on fastapi, 2.9% on dagster) and is kept in operators (`empty_when`, `EmptyWhen`) |
| S3 Tastemaker run | .127 | closed | The drafted rules (`no-cell-copies`, `static-domain-interfaces`, `env-beside-struct`, `test-only-features`) and specs (domain 0.1.0, nu-hex 0.4.0) on their own cases and on the stub workspace | Every rule's cases pass and fail as written; the stub workspace has 0 findings, or each becomes a sheet change | 12 assets made real; each passes its cases under build 139's `tm` (220 of 220 versions hold); the new rules find nothing on the stubs and catch 28 planted violations. Still to make: `use-case-ports` 0.2.0 with `use-case` 0.1.4, `no-public-options` 0.3.0, ryo `language` 0.5 |
| S4 Landing gate on build 139 | .128 | closed | `build/ports/landing/landing-gate.sh` end to end on build 139 against itself | Exit 0 with every step 0 | PASS in 43 min 39 s: identity both orders, 294 of 294 cases, 34 controls, 12 of 12 workloads, parity 12,770 / 2,644 / 1,015, only the 4 known failing tests. Its step 4 timings are noisy (6.6%), so cell bars come from `window-nine.sh` |
| S5 Per-crate split | .129 | closed | `price-root-split.py` mapping instructions to new crates by file path (`checks/crate-map-from-moves.tsv`, through `CRATE_MAP_FROM_MOVES` in `gate-paths.conf`) | 0 instructions unmapped; build 139 against itself unchanged | Every instruction in a known file maps to exactly one new crate; totals equal the module-name mode (kept as `PRICE_CRATE_BY=names`) |
| S6 Costs only the built code shows | landing gate of each crate | open | Plan size per rule (`Cut.steps`, estimated 2.5 MB for 413 rules), the load's plan at start-up, parse share, two-probe symbol lookups, one witness program per language, one shared `Screens`, decoding answers in the worker, a validate call, corpus stats and project lookups, spawn cost per shard, `Rows::write` per file, interning into a worker's layer, cross-request repeats | No bar-table cell worse than build 139; start-up within its bar; each item a named line of the landing's per-crate report | Taken at each crate's landing (benchmarks decision 9) |
| S7 Injection timing | integration lane | open | Form A against form C over 10 million cell reads (`di-prototype/crates/edge/src/bin/bench.rs`) | Confirms the table spike's `dyn` read cost (+0.28% fastapi, +0.67% dagster); the injection rule does not wait on it | Pending; the prototype's tests pass (5 of 5, `cargo check -D warnings` clean) |

Inputs and tools of the open spikes:

| Spike | Inputs | Tools |
|---|---|---|
| S1 | Branch `claude/spike-table-port` (`d98af47df8` variant C; `98fd2fdee9` with counters), worktree `/workspaces/ryo-spike-table`; build 139's kept images (`gate-paths.conf` `REFERENCE_IMAGES`, `REFERENCE_REVISION` `2a207464c`), control `CONTROL_IMAGES` `5e10c3cbd`; fastapi and dagster | `gate-paths.conf` (`PRICE_CPUS=4-9`, `PRICE_PASSES=3`), `one-engine/scripts/price-line-run.py` and `price.py` pairs, `price-root-split.py` per crate |
| S6 | The built crates at each landing | `window-nine.sh`, `price-line-run.py`, `price-root-split.py` |
| S7 | `di-prototype/` in an integration tree (the shell guard refuses `cargo run` for a builder) | `cargo run` in an integration lane |

Settled by S2: U-operators-07, U-operators-08, U-operators-m02, U-operators-m03, U-operators-m05. Settled by S3: U-K04,
U-project-01, U-screen-08, U-operators-09, U-plan-09, U-programs-08, U-relations-07, U-ryoql-07, U-symbols-05, U-cli-02,
U-sdk-04, U-lint-10, U-validate-04, U-languages-09, U-corpus-07, U-language-05, U-language-10, U-language-12,
U-scheduler-02, U-store-10, U-sdk-m05, U-language-m05, U-tm-rules-m03. Settled by S4: U-K05, U-K07, U-K10, U-HOST,
U-project-11, U-benchmarks-01, U-benchmarks-02, U-benchmarks-07, U-benchmarks-08, U-benchmarks-09, U-operators-04,
U-ryoql-02, U-HEAD, U-languages-01, U-benchmarks-m01, U-cli-m01, U-cli-m03, U-cli-m04, U-cli-m05, U-cli-m06, U-sdk-m04,
U-languages-m01, U-cache-m05. Settled by S5: U-K06, U-benchmarks-06.

### 6.2 Unknowns still open (S1, S6, S7)

| ID | Where | The unknown | Spike |
|---|---|---|---|
| U-K01 | domain/table/spike-c.md; PLAN.md; every sheet line marked UNPROVEN | Variant C of the table contract passed on the PM's ruling after build 139 counted twice differed by -0.053% on fastapi (bound 0.05%); the std::path cause is inferred | S1 |
| U-table-05 | domain/table/sheet.md | that the store's real reader (the store sheet's `WorkerReader`, one enum for computed and filled tables) keeps owned reads as cheap as B's `OwnedColumn(&[u64])`: an enum cursor matches its variant per `at`. … | S1 |
| U-cli-07 | edges/cli/sheet.md | Whether `ryo_store::Stores` implements `ryo_table::Tables` as `LintParts` needs: the store sheet's claim; UNPROVEN until the table spike passes. ADV: the store's `Store` is not `Send` by design (store review S4); lint's adversari… | S1 |
| U-language-06 | outbound/language/sheet.md | The cost of one copy per column in `TableFill::column` against today's lent `FilledColumns` buffers (the executor keeps spare buffers per relation, `packet.rs`): not measured. | S1 |
| U-store-01 | outbound/store/sheet.md | The spike: not run (`domain/table/spike.md` absent). Every `impl ryo_table::*` line is UNPROVEN; whether per-cell `cell` through the reader costs more than +0.2% instructions is exactly its question. | S1 |
| U-store-02 | outbound/store/sheet.md | Whether pools inside the `Store` value (decision 3's alternative) cost anything against the thread-local pools: not measured. | S1 |
| U-store-04 | outbound/store/sheet.md | `TableFill::take` (decision 4 (i)) and the spare per `PreparedShape`: drafted from `Packet::spare`, not measured; the python `fillers` bench's `growth-percent` is the measure once its lock exists. | S1 |
| U-UNPROVEN | PLAN.md; adversarial-review-perf-gains.md; application/execute/api.txt; application/execute/sheet.md; application/project/api.txt; application/project/sheet.md; application/project/sheet.md; application/screen/api.txt; application/screen/api.txt; application/screen/api.txt; application/screen/api.txt; application/screen/api.txt; and 75 more lines (appendix B lists them) | Every listing line that names a ryo_table type is marked UNPROVEN until the table spike passes; several sheets still say variant C has not run (stale: spike-c.md ran and passed by ruling only) | S1 |
| U-table-m10 | domain/table/sheet.md | / 37 / live; store, sdk, cli / jemalloc -14 to -17%; second-half allocations -67 to -73% / "tables released on the worker that made them (per-worker pools)" / `Tables::release`; the pool and its size classes are the store's. **AD… | S1 |
| U-table-m11 | domain/table/spike.md | - F6: cold_pred's per-row `dyn Fn` stays; not measured. | S1 |
| U-store-m01 | outbound/store/adversarial-review.md | plain columns only inside the store's packing. The five sites' change is NOT MEASURED (sheet 11). | S1 |
| U-store-m02 | outbound/store/sheet.md | `domain/table/spike.md` records a pass; variant B failed (+0.494% dagster against +0.200%) and variant C has not run. | S1 |
| U-store-m04 | outbound/store/sheet.md | / 37 / pools for columns, tables and per-file buffers: jemalloc -14 to -17%, second-half allocations -67 to -73% / the column pool by size class, its 32 MB total and 1/16 cap, the column-list and answer pools, the index buffers, … | S1 |
| U-execute-05 | application/execute/sheet.md | `open` per worker for all languages.** The tip dispatches per language (`dispatch` and its shards run once per reader) with a fresh `Run` and pool share per shard; the draft opens one scratch per worker over every languag… | S6 |
| U-project-03 | application/project/sheet.md | Cross-request repeats: the tip answers an equal closed rule over equal inputs once across the requests of a batch (`readers.duplicate`, `Evaluated`, `batch.rs`). ADV: resolved, `run` is once per call over every request. Not m… | S6 |
| U-screen-02 | application/screen/sheet.md | Not measured: `any_word` against the tip's `any_symbol`, and one witness program per language against the tip's one per admitted set (`Retained::merged`); per-file work stays bounded by the active pairs' `selected` mask. | S6 |
| U-plan-03 | domain/plan/sheet.md | Not measured: the size of `Cut.steps`, pack-wide per rule. Estimated at about 2.5 MB for 413 rules over about 6,000 steps; the step count is not counted. A sorted per-file step list per rule is the alternative if memory say… | S6 |
| U-plan-08 | domain/plan/sheet.md | Whether a step that rules cut differently is common enough to cost row 20 anything. The split is per (step, scope) pair; how many steps split on the Ruff pack was not counted. | S6 |
| U-relations-02 | domain/relations/sheet.md | How often `Rows::write` is called per file at the tip, and what the `dyn` costs; no profile was read. | S6 |
| U-ryoql-04 | domain/ryoql/sheet.md | The parse share of Python start-up (inside the 95-98 ms batch lowering and the 64 ms RUF100 re-lowering) is not measured; no figure for bdd9c5fc54 was found. | S6 |
| U-symbols-08 | domain/symbols/sheet.md | **[adv]** Not measured: decision 3 (A)'s per-occurrence probe of the worker's table against today's per-file table plus one `Run::sym` per distinct word; the two-table lookup against today's one probe. Not traced: whether a close… | S6 |
| U-lint-07 | inbound/lint/sheet.md | **The cost of decoding answers inside the worker job** (execute decision 5) against the tip's delivery, which renders after the epoch in parallel chunks of 128 or more (entry.rs): not measured. | S6 |
| U-validate-06 | inbound/validate/sheet.md | The cost of a validate call and of rebuilding its composition per SDK call: not measured. | S6 |
| U-corpus-01 | outbound/corpus/sheet.md | **The syscall arithmetic.** With no stat in a listed inventory, the draft's stats are the tip's by construction (a read's `fstat`, a `stat` to group or shard), minus those the read answers (`host_columns.rs`, `closed_wor… | S6 |
| U-corpus-02 | outbound/corpus/sheet.md | How many project lookups** (`FileProject::entry`) dagster or the Tastemaker check makes: the allocation removed from `observe_entry` is argued per lookup, not counted. | S6 |
| U-scheduler-07 | outbound/scheduler/sheet.md | 753bddbb90's perf effect (thread spawns per shard against the pool) was never measured; I found no record. | S6 |
| U-PLAN-m05 | PLAN.md | / 12 / 11-25 / fill on first use / fact filling; screening; driver / not measured / live / | S6 |
| U-adversarial-review-perf-gains-m01 | adversarial-review-perf-gains.md | - **Row 20**: the plan sheet records a loss, not measured: the tip's per-reader merge of `Base` steps bound to one | S6 |
| U-execute-m02 | application/execute/sheet.md | / 12 / fill on first use (not measured) / live / The crate's private `PlanInputs::facts(relation, demand)` calls the lent file's `fill_columns` the first time a step or the screen reads a relation, once per file (`NumberedFacts::… | S6 |
| U-screen-m01 | application/screen/adversarial-review.md | `selected` mask (`CS/pairs.rs`). A larger witness program per language is not measured. | S6 |
| U-screen-m02 | application/screen/adversarial-review.md | none. The direction is a gain, but it is not measured. | S6 |
| U-screen-m03 | application/screen/api.txt | # Owns: which of a file's programs can produce a row in that file, decided before they run. It does not run a program, | S6 |
| U-screen-m05 | application/screen/sheet.md | witness evaluator reading in place against the tip's copied `WitnessTables` is not measured; the gate (gate-nocopy.md) decides. | S6 |
| U-plan-m01 | domain/plan/adversarial-review.md | / 20 / yes, small loss / Hash-consing in `lower` shares equal steps. B5 splits only steps whose scope differs. Lost: the tip's per-reader merge also unifies `Base` names bound to one host table (`Rc<Table>` key, shared.rs).… | S6 |
| U-plan-m03 | domain/plan/adversarial-review.md | not measured). It is kept, because every runtime read is O(1). A sorted per-file step list is the alternative if | S6 |
| U-plan-m04 | domain/plan/sheet.md | / 20 / one shared plan per reader (64.064 -> 52.952 CPU-s) / steps hash-consed in `lower` (`numbering::interned`) so equal steps of different rules are one `StepNumber`; no caller merges plans again (review B4): the one plan is s… | S6 |
| U-plan-m05 | domain/plan/sheet.md | lowering is that room; not measured. | S6 |
| U-relations-m02 | domain/relations/sheet.md | / 12 / live; language, execute / not measured / `FactForm`: a `NodeTable` relation is never filled, a `Filled` one is filled at first read (executor `check_session.rs`) / | S6 |
| U-ryoql-m01 | domain/ryoql/sheet.md | build/ports/stage2/trial-1/summary.txt line 3); the parse share is not measured. Depends on | S6 |
| U-ryoql-m02 | domain/ryoql/summary.md | parameter types). It does not turn the program into a plan, and it does not run the checks that need an input's columns; | S6 |
| U-validate-m01 | inbound/validate/summary.md | Uncompilable { error: RefusedQuery }, // valid text the plan cannot run | S6 |
| U-corpus-m02 | outbound/corpus/adversarial-review.md | equal for File, Directory, Unknown; `project_test.rs` not run); the stat count after the fixes (reasoned equal to the tip, | S6 |
| U-corpus-m03 | outbound/corpus/adversarial-review.md | not measured). | S6 |
| U-language-m08 | outbound/language/sheet.md | / 12 / fill on first use (not measured) / `NumberedFile.facts: &mut dyn FactSource` lent for the whole visit; `fill` called per relation when a step first reads it, at most once per relation per file (ADV: stated); `fills_are_com… | S6 |
| U-language-m10 | outbound/language/sheet.md | (not measured); `Demand::Exists` lets a filler stop at the first row (the tip's executor has `fill_len` for this, | S6 |
| U-language-m11 | outbound/language/sheet.md | the nine (only python, go, rust, typescript have project relations), and left as it is: not measured. | S6 |
| U-language-m12 | outbound/language/sheet.md | not measured. What we get with a change: the project rows gathered into columns inside the language and handed over | S6 |
| U-scheduler-m01 | outbound/scheduler/sheet.md | "the scheduler's own cost: not measured"). | S6 |
| U-scheduler-m02 | outbound/scheduler/sheet.md | / Tastemaker check, one and ten workers (the bar row; `gates.tsv` ten-worker columns) / the session on thread 0 by `on_owner`; shards by `jobs::run` over rayon; `worker_cpu` printed from `jobs::run`'s `f64` / no `on_owner` (the l… | S6 |
| U-perf-gains-m01 | perf-gains.tsv | 12 11-25 fill on first use (4b6cf1c93); a two-step fill tried and reverted fact filling; screening; driver outbound/language; application/execute; domain/operators; application/screen crates/ryo/crates/executor/src/reader_r… | S6 |
| U-perf-gains-m02 | perf-gains.tsv | 14 11-24 warm store: findings by file version, full hit answered before preparation kept store outbound/cache; inbound/lint crates/ryo/crates/executor/src/check_session/replay/stored.rs, crates/ryo/crates/executor/src/check… | S6 |
| U-perf-gains-m03 | perf-gains.tsv | 17 11-24 the Tastemaker check submits its calls in rounds (prototype db28b15d9 in the benchmark's linked copy, not a tip ancestor; re-made in the product as 567805accc on 11-26: the analysis port takes an ordered batch) SDK… | S6 |
| U-perf-gains-m04 | perf-gains.tsv | 20 11-24 one shared plan per reader; step results reused per file version (5aee5787c) plan shape; driver domain/plan; domain/operators; application/execute crates/ryo/crates/query_language/src/domain/plan_lowering/shared.rs… | S6 |
| U-K03 | di-prototype.md :85, :151; stub-compile.md | The DI prototype's tests and its A-vs-C timing were not run (shell guard) | S7 |

## 7. Behaviour

```gherkin
Feature: no guesses in the plan

  Scenario: a sheet states an unchecked claim
    Given a sheet line says a cost was "not measured"
    When the sweep reads it
    Then it is listed with class MEASURE and the spike that settles it

  Scenario: a measurement settles a row
    Given spike S5 passes its bar
    When the PM records the result
    Then each row S5 settles is FACT, with the result on its sheet
```

## 8. Performance

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| Every bar-table cell touched by an S6 item | measured beside the new tree | no worse than build 139 beyond its noise floor |

## 9. Dependency injection and measurement

None.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Main's lint report fields `work`, `features`, `handovers`, `dependencies` (U-OWN-02) | Not carried: nothing fills them at build 139 (inbound/lint decision 8) | Accepted | Per-file counts are kept; the per-step observer is dropped |
| 2 | Main's execution seam words and `PublicationUseCase` (U-OWN-03) | Superseded, not carried: programs loads rules and symbols gives run-wide `TextId`s (domain/programs decision 8) | Accepted | Nothing needs to be made portable |
| 3 | `ElementSets` on build 139's SDK surface (U-OWN-04) | Carried on domain/tree beside `KindSet`, private unless a reader needs it (domain/tree decision 6) | Accepted | Dropping a public SDK item needs the owner's word |
| 4 | Build 133's `WorkNotice` and work allowance (U-OWN-05) | Not brought back; a later feature (application/execute decision 10) | Accepted | The memory budget and per-file counts cover the need |
| 5 | Unread files of a cross-file rule: per call or per request (U-OWN-06) | Per request: `CrossFileAnswers.unread: Box<[RequestUnread]>` (application/project decision 10) | Accepted | One list per call loses which request asked |
| 6 | Build 133's `PlanCodecPort`, `FileScanUseCase`, `TextIds` (U-OWN-07) | `FileScanUseCase` superseded by execute's `ScanUseCase`, `TextIds` by symbols' `TextId`; `PlanCodecPort` dropped (application/execute decision 11) | Accepted | Plans are prepared once per load in memory |
| 7 | Costs only the built code shows (U-OWN-08) | Measured at each crate's landing gate as named lines, not by spikes up front (benchmarks decision 9) | Accepted | A spike per item would rebuild most of the crate it measures |
| 8 | The tip's distribution proof tests (U11-01) | As edges/cli tests.tsv records | Accepted | |
| 9 | The three smoke tests on `tests/smoke.rs`, `test = false` (U11-02) | Release-only, as the cli spec places it | Accepted | |
| 10 | Tests of the dropped whole-session store (U11-03) | Dropped with the store (outbound/cache decisions 14.1 and 14.4) | Accepted | |
| 11 | Tests left on no-caller evidence (U11-04) | Restated over programs' load and the fill contract | Accepted | A test is never dropped on dead-code evidence |
| 12 | The catalog adapter's `fails` test (U11-05) | Out of reach by type: the compiler proves it | Accepted | `Catalog` cannot fail |
| 13 | Build 133's scan and load scenarios not carried (U11-06) | As the `tests-coverage.tsv` "not restored" rows record | Accepted | |
| 14 | `PlanInputs` and the store (dataflow D2) | `PlanInputs<S>` answers `FactRows<S::Table>` and `HeldRows<S::Table>`; `fill` takes the store `run` lends; `run` makes each reader from the buffers' store; cross-file inputs are the store's populations (domain/operators decision 8) | Accepted | One store, no alias |
| 15 | `ProjectToRead` and its parts (dataflow D12) | The tip's fields in the language's words; `Repository { Disk, Given }` (outbound/language decision 10) | Accepted | |
| 16 | Use cases no edge reaches (dataflow D14) | `Description` kept with no caller, flagged; the other callers are `# CALLS` lines (domain/relations decision 7) | Accepted | Contracts are not dead code |
| 17 | Host text cells (dataflow D15) | `ScratchParts.symbols: &mut Dictionary`, as build 139's `bind_tables` interns into the worker's run (application/execute decision 13) | Accepted | |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| S1: the table contract re-measured | ryo-fmx3.1.13.23.4.121 | In progress |
| S6: the costs of 6.2 | each crate's landing gate | They need the built crates |
| S7: form A against form C timing | the integrator | Needs an integration lane |
