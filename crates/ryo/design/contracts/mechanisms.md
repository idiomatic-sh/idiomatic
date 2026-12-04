# Mechanisms: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.136 | mechanism audit: every place the drafted contracts change how build 139 works | closed |
| ryo-fmx3.1.13.23.4.120 | inventory of every unknown in the plan (found M46 and M47) | closed |
| ryo-fmx3.1.13.23.4.121 | re-measure the table contract (variant C) with the repaired gate; prices M6's keyed read (K2 arm) | in progress |
| ryo-fmx3.1.13.19 | one admission (M48), a later perf iteration | open |

## 1. Purpose

The rebuild moves build 139's mechanisms behind the new contracts; it never redesigns how something works. Owner: "take
what we already learned and just put it into a sensible architecture that would allow us to continue iterating on perf".
A mechanism change is a later perf iteration, measured on its own against the rebuilt tree. This page lists every place
where a draft touched how build 139 works, and the fate of each.

Status: drafted, not reviewed.

## 2. Scope

| In | Out |
|---|---|
| 49 mechanisms (M1 to M49): build 139's way, the draft's way, the fate, and what goes behind the contract | Additions with no build 139 mechanism behind them, and behaviour changes that are not mechanisms (section 10, not counted) |
| Where each fate is applied | The later perf iterations themselves (section 11) |

## 3. Definitions

| Term | Meaning |
|---|---|
| Build 139 | The frozen reference build, commit `2a207464c` (`/workspaces/idiomatic-public-benchmark`, read-only). |
| Draft | The contract drafts in this folder (sheets, listings, summaries, work orders). |
| REVERT | The draft changed how build 139 works, and nothing measured the draft's way better with the owner asking for it. Build 139's mechanism goes behind the contract, owned by the crate named. |
| RELOCATE | The same mechanism, only moved, renamed or re-typed (no Option, newtypes, enums for bools, DI). |
| REMOVED | Neither build 139's mechanism nor a new one: the contract's NOCOPY design, priced by a spike arm (owner: "unless we can capture this as a tm violation we need to stub it out right now"). |
| SUPERSEDED | The mechanism is dropped as its own concept; another contract provides what it gave. |
| KEEP | The draft's mechanism stays because it was measured better AND the owner asked; both are cited. |
| NOCOPY | Hot data stays in the store (PATTERN.md section 8; gate-nocopy.md). A packed-rows type owned by the store satisfies it. |

Path abbreviations (build 139 side):

| Prefix | Path |
|---|---|
| (none) | `crates/ryo/crates/executor/src/` |
| `X/` | the same prefix, written explicitly |
| `CS/` | `X/check_session/` |
| `F/` | `X/finish/` |
| `SDK/` | `crates/ryo/crates/sdk/src/resources/linter/lint/` |

Draft paths are in this folder. A decision is cited by its sheet line (section 10), which `checks/decisions.py` copies
into DECISIONS.md.

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| every crate's sheet section 10, listing, brief and moves.tsv | build 139 at 2a207464c (read-only) | contract reviewers, builders, `checks/decisions.py` (via the sheets) | mechanism |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None.

### 5.2 Ports (what the crate needs or implements)

None.

### 5.3 Factories (how an edge builds it)

None.

### 5.4 Key types

The store calls that carry build 139's mechanisms (M1, M3, M4, M47):

```rust
/// Packs a file's carried table once per crossing in the worker (M3: build 139's `World::carry`, handed the file, the
/// columns the cut reads and the hand-over's numbers), so the hand-over holds packed blocks, never an unpacked table.
pub fn ryo_table::tables::interface::Tables::pack<N: ryo_table::CarryNumbers>(&mut self, &Self::Table, ryo_table::CellWord, &[ryo_table::ColumnNumber], &mut N) -> Result<Self::Packed, ryo_table::TableError>;
/// Re-numbers a packed block's files and words into the coordinator's numbering, once per block (M4: build 139's
/// `CarriedBlock::receive`).
pub fn ryo_table::tables::interface::Tables::renumber(&mut self, Self::Packed, ryo_table::FileRenumbering<'_>, ryo_table::WordRenumbering<'_>) -> Self::Packed;
/// Opens a rule's packed answer rows, once per rule per file; execute writes each typed kept row once (M1: build 139's
/// packed answers, `typed` building `Row.words`).
pub fn ryo_table::tables::interface::Tables::write_answers(&mut self, &Self::Prepared, ryo_table::RowCount) -> Self::AnswerWriter;
/// Writes a table whose columns are kept past its step, sized exactly and outside the worker's pool (M47: build 139's
/// `Table::retained`, called at its seven sites).
pub fn ryo_store::Store::write_retained(&mut self, &ryo_store::PreparedShape, ryo_table::RowCount) -> ryo_store::WorkerWriter<P, I>;
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-MECH-01 | A crate MUST carry build 139's mechanism unchanged unless its row's fate is KEEP, REMOVED or SUPERSEDED. | The rows below; each crate's sheet section 10, listing and work order |
| REQ-MECH-02 | A KEEP MUST cite both a measurement showing the draft's way better and the owner's request. | The KEEP rows (M25, M26, M27) |
| REQ-MECH-03 | Every REVERT MUST still satisfy the owner's other rules: no `Option`, no bare primitives, the USE CASES / PORTS / FACTORIES surface, DI (PATTERN.md rule 3), and NOCOPY. | check-plain.py, check-types.py, check-di.py, dataflow.py |
| REQ-MECH-04 | A mechanism change MUST land as a later perf iteration measured against the rebuilt tree, never inside the rebuild. | Review of each work order |

## 7. Behaviour

```gherkin
Feature: Fate of a mechanism

  Scenario: The draft redesigns a mechanism without measurement and request
    Given build 139 does something one way and the draft another
    And no measurement shows the draft's way better with the owner asking for it
    When the mechanism is assessed
    Then its fate is REVERT
    And build 139's mechanism goes behind the contract of the named crate

  Scenario: The draft only moves or re-types a mechanism
    When the mechanism keeps its behaviour and only its place, name or types change
    Then its fate is RELOCATE

  Scenario: The draft's mechanism was measured better and asked for
    Given a measurement and an owner request are both cited
    Then its fate is KEEP
```

## 8. Performance

Every mechanism below carries a measured behaviour of build 139 that the rebuild must not change unless its fate says
so.

| Fate | Rows |
|---|---|
| REVERT | 18 |
| RELOCATE | 25 |
| KEEP | 3 |
| REMOVED | 1 |
| SUPERSEDED | 2 |
| **Total** | **49** |

| # | crate | mechanism | build 139 (2a207464c) | draft | fate | what goes behind the contract |
|---|---|---|---|---|---|---|
| M1 | execute, table, store, lint | a rule's answer in one file | packed answer rows: `Reported { rows: Box<[Row]>, issues }` per (request, file) slot (`F/answer/report.rs:5-9`); `Row { layout: Arc<Layout>, words: Box<[u64]>, place: (u32, u32) }`, the layout shared per emit (`F/answer.rs:24-30`, `:60-75`, `:100-105`); each kept row typed once by `typed` (`F/answer.rs:293-340`) and placed by `Row::locate` while the tree is lent (`:199-230`) | one store table per rule per file, `RuleAnswer::Rows { table: S::Table }` with two Number columns for line and column (execute/api.txt:67; execute decision 5, execute/sheet.md:823); lint packs it with `Tables::pack` (execute/api.txt:140) | REVERT | the store owns build 139's packed answer rows: `Tables::Answers` (the store's `AnswerRows`), written once per kept row per rule per file through `Tables::write_answers`; execute types each kept row and writes it there (`typed`, `Layout`, answer.rs:24-58, :293-340), as it reads the run's paths and texts the store may not import (store decision 9); lint decodes the rows (answer.rs:107-198, :232-260); execute's `RuleAnswer::Rows { rows: S::Answers }`; perf row 18 (329 -> 58 MB retained) is these rows. Measuring answers-as-tables is a later perf iteration |
| M2 | symbols, lint | the words a kept answer names | `answer::Words` (`F/answer.rs:16-22`), shared behind `Arc<RwLock<Words>>` per worker run (`run.answer_words`, `F/answer.rs:51-54`), filled by `typed` from `run.text` (`:268-277`, `:326-329`) and read by `Row::decode` (`:142-164`) | a small frozen dictionary of only the texts kept findings name, no lock (symbols decision 5, symbols/sheet.md:500) | REVERT | the answer words travel with M1's rows: `Words` behind its lock, filled by execute's `typed` and handed beside each `S::Answers`, read by lint's decoding; the store's `AnswerRows` holds cells only (it may not import the run's texts; store decision 9); symbols keeps no answer dictionary of its own |
| M3 | cross_file, table, store | how a file's carried table leaves the worker | `World::carry` in the worker, per file per crossing (`CS/frontier.rs:304-405`): unobserved columns `Words::Constant(NULL)`, an all-home File column constant, fixed columns `Words::pack` by width, File/Node/Symbol cells re-numbered into the worker world's run; held as `Rc<Block>` in `FileFrontier` (`:186-199`) | `CrossFileSink::rows` keeps the file's table unpacked in the worker's store until `receive` packs it with `Tables::pack` (project/api.txt:58-59, :52; table/api.txt:68) | REVERT | `Tables::pack` is build 139's `World::carry`: once per file per crossing at `rows` time, in the worker (execute packs: `CrossFileSink::rows(.., S::Packed, ..)`), handed the file, the columns the cut reads and the hand-over's `CarryNumbers` (`FileHandover` implements it: `World::file` and `syms`), so an unobserved column and an all-home File column carry no payload and File, Node and Symbol cells are re-numbered in the same pass (table decision 9); `S::Packed` is the tip's `population::Block` (`F/population.rs:158-167`) holding the step's shared `Shape`; `FileHandover` holds packed blocks, never an unpacked table |
| M4 | cross_file, table, store | how a worker's hand-over reaches the coordinator | `World::transfer` makes one `Transfer` per worker: blocks de-duplicated by pointer, `Block::carry` into `CarriedBlock`, schemas interned, the worker's new words past `prefix` (`CS/frontier.rs:437-493`); the coordinator re-numbers files and words in path order (`World::receive`, `:498-529`) and copies each block once into its numbering (`receive_blocks`, `:531-555`; `F/population.rs:572-640`) | `Tables::lend` makes the receiving worker's owned handle on a packed table (table/api.txt:69); project decision 2: "a finished table frozen read-only, read by any worker with no copy" (project/sheet.md:730) | REVERT | no `lend`; the store has `Tables::renumber(Packed, files, words) -> Packed`, build 139's `CarriedBlock::receive`, called once per block by cross_file's join (the tip's `World::receive`, private to cross_file). The spike's U2 (lend) has nothing left to price |
| M5 | cross_file, store | how cross-file kernels read the joined hand-over | `Population` over pieces in file order (`F/population.rs:341-560`): `find`/`each_match` probe each piece, `full()` made whole only when an operator needs it (`:415-428`); closed workers read `SharedBlock`/`WorkerBlock` (`Arc<[Words]>`) with no copy (`:169-196`; `CS/frontier.rs:214-264`) | "a store table over the pieces, its postings and whole form lazy inside the store and kept across kernels and requests" (project/api.txt:105-109) | RELOCATE | the same pieces and the same lazy whole form, now the store's `Population` behind `PlanInputs::Input`: kernels read the pieces in hand through `Tables::pieces` and `Tables::reach` (build 139's `find` and `can_probe`, population.rs:468-527), a whole read reads `full()` (finish.rs:1724-1727); kept as M4's blocks are |
| M6 | table, store, operators | the keyed antijoin's probe keys | one copy of the left key column, sorted and deduplicated, then one probe per distinct key: `let mut ks: Vec<u64> = l.cols[pr.lk[0]].clone(); ks.sort_unstable(); ks.dedup(); ex.probe(.., &ks)` (`F/antijoin_kernel.rs:130-133`); on dagster 119,471 calls, 2,007,200 cells (domain/table/spec.md section 8) | `column_into` is not public (table/api.txt:144); the keyed read "reads by cursor" (execute/sheet.md:674; operators/sheet.md:408) | REMOVED | no `column_into` and no lent buffer: the keyed antijoin reads its left keys through the store's `Copy` cursor (`TableRead::column`, `ColumnRead::at`) inside the kernel and dedups them through the store's `distinct`; no-cell-copies keeps no exception. The narrowed spike's K2 arm prices this read against build 139's copy (gate-outcome.md section 8.9, S1) |
| M7 | operators | where a kernel's producers are made | inside the kernel, on demand: `self.eval`, the keyed pull `Exec::probe` (`X/finish.rs:1785-1796`), `Exec::lazy` (operators/sheet.md:367 cites `:1957`): a keyed read pulls only the right side's rows holding the left's keys | "inputs are made before the kernel"; "a keyed read is an index over a made input" (operators/sheet.md:364-376) | REVERT | `Run::run` evaluates as `Exec::eval` does: a kernel may pull a producer, and the keyed antijoin probes the right side by M6's keys. A reader borrows the table and a table is a shared handle, so node pulls inside a kernel are allowed; a relation fill inside a kernel goes through `PlanInputs::fill` with the per-file cache's interior mutability (the tip's `Lazy` in a `RefCell`, `X/reader_run/packet.rs:35-46`) |
| M8 | programs, execute, operators, relations | when rules are bound and the reader plan merged | per worker, per visit: `visit` binds every needed program (`bind`, `registry`, `run.sym` for clause words, `layout.declare`) and merges a `ReaderPlan` (`X/check_session.rs:951-991`, `CS/shared.rs`), each shard again (`CS/worker.rs:137-167`); a prepared program's caches are `Rc` and lazy (`ksel_prep`, `union_preps`, `antijoin_preps`, operators/sheet.md:357-362); a relation resolved by name and cached per run (`X/finish.rs` `Run::catalog`) | bound once at load, frozen, read by every worker; `open` binds nothing (programs decision 2, programs/sheet.md:560; execute decision 2, execute/sheet.md:791; operators/sheet.md:357-362; relations decision 3) | REVERT | a worker binds a language (or the unclaimed set) once, on its first file of it inside `scan` (`Bind::bind` through `ScanEnv::Bind`), and merges that language's reader plan, as the visit set-up binds only for a reader that has files (`X/check_session.rs:897-906`; execute decision 2); programs owns the binding code, execute calls it. Perf row 13's figures (prep 1.637 against 0.351 s; ten cores fastapi 3.619 -> 1.380 CPU-s) are a parked prototype's, not measured on build 139 (symbols/sheet.md:520-523): the frozen set is the first later perf iteration; operators' records that `Exec` and `Plan` make at a node's first ask (frame, consumers, views, preps, keyed forms, need records, empty answers; `X/finish.rs:491-505`, `:1220-1250`) stay first-ask, kept in the worker's `FileBuffers` across files, and a fault in one is met in the file that reaches the node (operators decision 12) |
| M9 | programs, plan | how many plans, and when they are merged | lowered per module catalog (`Schedule::prepare_many`), split into renumbered per-query plans (`X/lower.rs:194-203`), merged back per visit (`CS/shared.rs:42-54`) | one merged plan for the load (programs decision 3, programs/sheet.md:565) across every module catalog (programs decision 7, :597) | REVERT | lowered per catalog and split per query at load (`PlannedRule.steps`, `Lower::logical`), merged per worker at the worker's first file of the language (M8); equal steps across catalogs become one node in a later iteration |
| M10 | programs, language | the language facts a load needs | asked of the reader per visit (`declarations`, `expands`, `available`; programs/sheet.md:578) | `LinkedLanguage` answered once when linked (programs decision 5) | REVERT | asked at the worker's first file of the language, once per worker and language, with M8's binding; `LinkedLanguage` stays the type that carries the answer |
| M11 | programs, ryoql | an observing rule's producers | each producer's text pushed and parsed again (`X/lower.rs:101`; 64 ms of Python start-up) | named by rule id without text, each parsed once (programs decision 4, programs/sheet.md:572) | REVERT | producers carried with their text and parsed again; ryoql's `check_parsed` stays a listed call with no caller in this build (see Additions) |
| M12 | symbols, execute, cross_file | the worker's dictionary | each worker's run is its own, seeded with the empty word, the links and the public words (`reader::public_words`) at the visit (`X/check_session.rs:883-893`) and for its world (`World::declare_words`, `CS/project.rs:291-298`; `CS/worker.rs:139-142`); the coordinator re-interns each worker's words past `prefix` in path order (`CS/frontier.rs:498-529`) | one frozen dictionary read by every worker plus a layer per worker (symbols decision 2, symbols/sheet.md:474; `ScanScratch::symbols`, execute/api.txt:61; `Handover::new`, project/api.txt:56) | REVERT | `Dictionary` is seeded per worker with the declared words at execute's `open` (`Dictionary::seeded(programs.symbols())`, the tip's `declare_words`), not a layer over a frozen base; the prefix and the coordinator's re-numbering stay |
| M13 | symbols, language, languages, store | a language's words and the run's | each file's words in the language's `FileWords` (`X/reader_run/packet.rs:28-30`); a lent Symbol column passes when inside the file's dictionary and interns closed terms otherwise (`:376-392`); lent columns translated to run symbols once per column through the word cache on first read (perf row 39; `F/fact_view.rs`) | one dictionary: the language interns straight into the worker's layer; the store drops the translation (symbols decision 3, symbols/sheet.md:481; store decision 5, store/sheet.md:563) | REVERT | the language keeps its per-file `FileWords`; the store's lent-column read translates through the word cache as `fact_view` does. Perf row 39 (django 16.29 -> 13.93 CPU-s) is this cache |
| M14 | screen | when the screen is prepared | per worker: `Retained` in each shard's `ReaderState` (`X/check_session.rs:843-847`), `state.screens.merged(..)` per visit (`:904`; `CS/pairs.rs:427-436`), clause words bound by `run.sym` per worker | prepared once per language and shared by every worker, words in a frozen layer (screen decision 3, screen/sheet.md:631) | REVERT | `Screens` prepared per worker and language, on the worker's first file of the language (`PrepareScreensUseCase::prepare_screens` through `ScanEnv::PrepareScreens`; lint has no `ScreensPort`), words bound into the worker's dictionary (M12); the requirement cache once per rule and language for the loaded `Programs`, shared by every worker under one lock (build 139's `Program.requirements`, `X/check_session.rs:63-65`, `:134-142`): `ryo_screen::ScreenRequirements`, made by lint with each `Programs` it loads, kept beside it and handed through execute's `ScanInputs` (screen/spec.md section 10 row 9); patterns compiled on first use in `Screens` through operators' `Compare` (build 139's `Pattern.matcher`, `pair_summary/regexes.rs:105-121`); build 139's compiled-pattern memo `PREPARED` kept across workers, languages and calls as one memo `(Function, pattern text) -> Arc<bound comparison>` behind a lock in the preparation use case for the linter's life, each `Screens`' `OnceLock` filling from it, the lock taken once per pattern on its first use in a `Screens`; the one difference: one memo shared by the workers where build 139 kept one per pool thread (fewer compiles, the same answers; screen/spec.md section 10 row 10); the pattern answers per `TextId` kept in the worker's `ScreenScratch` across its files (build 139's `pattern_cache`, `X/check_session.rs:913`) |
| M15 | screen, execute | the screen's two passes and the fill between | two screens with the fill between: `FileSummary::excludes` (`X/check_session.rs:1175`), `packet.fill_numbered` (`:1223`), `Checks::exclude` (`:1286`) | one `screen` call per file, fills on demand (screen decision 4, screen/sheet.md:639) | REVERT | two calls with execute's fill between them: `screen_contents`, then the fill, then `screen_checks` (the use case keeps its order; the composition probe exercises both passes) |
| M16 | screen, execute | how the screen reads a filled relation | copied into the screen's own buffer: `packet.columns(.., out)` into `WitnessTables`, node cells stripped of the file number, closed terms interned (`CS/pairs.rs:281-297`; `X/reader_run/packet.rs:355-392`) | `ScreenFile::facts` lends a `Copy` reader; "no column is copied out of the store" (screen/sheet.md:497-511; screen/api.txt:77) | REVERT | the screen's columns are copied, written by execute's per-file view into a store table with `TableWrite::column` (the cells end in the store, so NOCOPY holds) and lent to the screen as `Facts<Reader>` |
| M17 | cross_file, operators | a node result seeded across requests | `exec.run_memo[i] = Some(table)` from the reuse memo (`F/session.rs:205-221`, `F/session/reuse.rs`) | not carried (project decision 9, project/sheet.md:784) | REVERT | carried: operators' `FileBuffers::seed(PlanNodeId, S::Table)` beside `rows`; cross_file's private memo calls it as `session.rs` does |
| M18 | execute | the per-file phase clocks | always taken: `thread_cpu()` around prepare, read and parse, screen and evaluate (`X/check_session.rs:897`, `:911`, `:1001-1007`) | "filled only under the `bench-hooks` feature, zero otherwise" (execute/api.txt:80) | SUPERSEDED | no engine crate reads a clock, and no feature selects one: the default and gate builds pass `InstrumentsOff`, so the phase clocks are zero there; build 139's `ScanClocks` keys (`read_parse`, `screen`, `evaluate`) come only through the injected run-counters adapter (`InstrumentsRunCountersAdapter`) at execute's points, under build 139's names, real only in `ryo-profile` and the `*_metered` images (owner: "we noop them when we dont want to measure"; profiling.md 1.7, decision O9) |
| M19 | lint, scheduler, cache | what one call keeps for the next, and where | a `Live` session per linter in a thread-local map (`SDK/session/entry.rs:3-5`), keyed by `NEXT_SESSION` (`SDK/executor.rs:19-20`) and released when the linter drops (`SDK/entry.rs:82-88`), the call run on the pool's owner thread to reach it (`on_owner`); between calls it reuses answered (file version, binding) pairs (`X/check_session.rs:265-275`, `:518`; `CS/replay/batch.rs:486`), built project populations (`CS/replay/batch.rs:494-498`, `:700-707`), admissions per program and host schema (`:266-273`), interned host tables (`SDK/session/call_cache.rs:116-131`), the selection memo with the glob filters (`call_cache.rs:168`; `SDK/session/entry.rs:302-311`) and each program's screen requirements (`X/check_session.rs:63-65`, `:134-142`) | one path (owner D4): lint calls `KeptRunPort::lookup` and `keep` on every call and never branches on the adapter it holds (`off()`, `cached(memory)`, `cached(file)`; inbound/lint spec.md decision 4); each of the six kept things moves as it is: (1) answered pairs in the cache's record behind `cached(memory)` or `cached(file)` (nothing kept under `off()`, a one-call process's whole use); (2) populations, (3) the `LoadedRules` of each host-declaration set, (4) interned host tables, (5) the selection memo and glob filters, (6) one `ScreenRequirements` beside each loaded `Programs` (ledger L85) in the lint session on the owner thread, keyed by the `LintUseCaseImpl`'s session number and released by its `Drop` through `on_owner`; no `Screens` | KEEP | the code's way, one path and no branch on the adapter; owner decision D4: "4. you should do what is best for ryo's perf profile and tm will figure it out after" / "why no cache" / "cache was one of our crates and concepts" / "wgy wouldw e have a switch" / "we've worked hard to avoid ... many paths and just hve a single one"; whether releasing any of the six between calls is better for Ryo's cells is a lever measured after the move (levers.md); the scheduler keeps `on_owner` |
| M20 | execute, store | answers that answer nothing | `Ok(Reported::default())` and the `EMPTY` slot marker (`CS/report_slots.rs:7`) | `RuleAnswer::Empty`, no table made (execute/api.txt:65) | RELOCATE | the same: nothing is made for an empty answer |
| M21 | execute | the per-file fill, shared by the screen and the steps | one `Packet` per file, filled on first use through `Lazy` (`X/reader_run/packet.rs:31-46`; perf row 12) | "two ports, one cache behind them" (execute decision 4, execute/sheet.md:813) | RELOCATE | the same per-file cache behind `PlanInputs` and `ScreenFile` |
| M22 | execute, store | the worker's memory | thread-local pools per worker (`F/recycle.rs`), sized by `PoolBudget::for_workers(shards.len())` per shard (`CS/worker.rs:194`) | one pool per worker, thread-local inside the store, opened from the injected `StoreFactory::worker(WorkerShare)` (execute decision 8; store decisions 3 and 4, store/sheet.md:515, :531; table/api.txt:90-93) | RELOCATE | the same pools and the same budget; the factory only decides who opens them (DI) |
| M23 | execute, cross_file | a file's share of the project relations | `Layout::read_file` then `Layout::slice`, called from `visit` (`X/check_session.rs:1392-1428`) | `ProjectTables::file_tables`, once per file (execute decision 3) | RELOCATE | the same reads behind the port |
| M24 | execute | the file's tree across files | one `HeldFile` scratch per visit, its `NodeTable` reused for every file (`X/check_session.rs:850-855`, `:925`) | one `FileTree` in the worker's scratch, reused for every file (execute/api.txt:63) | RELOCATE | the same reuse |
| M25 | execute, operators, table | readers, cursors, shapes and set calls on the hot path | `Rc<Table>` with public `cols`, `fact_view::Fact`/`Column` read in place, `ksel_one`'s inline sort | variant C: `Reader<'t>: TableRead + Copy` over the table, `ColumnRead: Copy`, `prepare` once per step, `write(&Prepared, RowCount)`, `distinct` in the store, `Run<S>` generic (table/api.txt:58-66; operators decision 1) | KEEP | measured: variant C -0.294% dagster against build 139, findings equal; fastapi's -0.068% is INVALID by its own noise rule until S1 re-measures (domain/table/spec.md section 8); asked: the table contract (table decision 1, "logical words only") |
| M26 | cache, lint | what the kept cache holds | the whole session (`replay/stored.rs`, 1,665 lines; perf row 2, live: Django 290 MB, fastapi 53 MB of which 48.9 MB frontier blocks) | findings only, no carried row kept (cache decisions 1 and 5, cache/sheet.md:519, :551; project decision 3) | KEEP | measured: the findings-only store is 261 KB against 53 MB on fastapi; cold with the cache 1.39 s / 177 MiB against 4.26 s / 499 MiB (bead ryo-fmx3.1.11.14); asked: that bead's "DECIDED (transplant rule: we already know what is fast): public Cache modes are None and the old image's FINDINGS-ONLY store" |
| M27 | lint | the whole-call memo | `completed_calls`, up to 128 reports per pool, keyed by a blake3 `CallKey` (`SDK/session/entry.rs:66-74`, `:103`, `:529-556`; `X/check_session/query.rs:24-54`) | dropped (lint decision 3, lint/sheet.md:617) | KEEP | measured: perf row 10, +600 M instructions of hashing for 205 reused calls of 46,831 ("unjustified"); asked: the owner's "make it now": dropped |
| M28 | cache | an unchanged rerun | the whole-session store answers a full hit before preparation (perf row 14, live: Django 62.0 -> 32.1 ms; `replay/stored/request_answers.rs`) | an unchanged rerun replays every rule's last answers, the cross-file ones too (cache decision 3, cache/sheet.md:537) | RELOCATE | the same full-hit replay, on M26's findings-only store |
| M29 | cache | the build identity | `blake3::hash(id)`, else of the executable's bytes (`replay/stored.rs:452-454`) | from the binary's build id, hashed only when stripped (cache decision 2, cache/sheet.md:525) | RELOCATE | the same identity, made once at the edge |
| M30 | corpus | content hashing | only the kept store hashes what it keeps (`replay/stored.rs:1321-1335`) | a read computes no content hash (corpus decision 3, corpus/sheet.md:554) | RELOCATE | the same: no hash per read |
| M31 | corpus | stat calls per read | `std::fs::read` (one `fstat` on the open file, `X/check_session.rs:744`); a listed file's absence known from that read (perf row 51) | one `fstat` per read (corpus decision 5, corpus/sheet.md:567) | RELOCATE | the same one stat; main's before-and-after pair is not carried |
| M32 | corpus | path selection | the SDK's `PathFilter` (literal lists probed, prefix ranges, then globset; `SDK/session/call_cache.rs:12-40`) | one path-glob implementation, the SDK's, with `select` (corpus decision 2, corpus/sheet.md:548) | RELOCATE | the same matcher, moved |
| M33 | scheduler | running jobs | `jobs::run` over rayon, boxed closures, results in order (`CS/jobs.rs`) | `spread`, `workers_to_start`, boxed closures (scheduler decisions 2-4, scheduler/sheet.md:369-389) | RELOCATE | the same helper, one definition; lint reaches it as `LintEnv::Spread` |
| M34 | cross_file | where a cross-file finding is located | `locate_closed` after the run, from the bytes each visit verified (`X/check_session.rs:284`; `replay/batch.rs:849`) | `cross_file` locates from `RequestFile::Read`'s bytes (project decision 8) | RELOCATE | the same locate, one place: execute keeps one `Locate` per worker, `next_file` per file; project keeps one clone of its injected `Locate` per file id across a batch (`HashMap<usize, FindingCoordinates>`, `replay/batch.rs:849`) |
| M35 | cross_file, corpus | the project's disk memo | `Environment` built by the SDK (`SDK/session/entry.rs:432`), `Authority::observe` (`CS/project.rs:327`) | the memo kept in corpus (corpus sheet 5b, decision 1); the `impl FileProject` bridge over it is inbound/lint's, privately (lint holds the corpus value and builds every `observe`), since language may not import corpus | RELOCATE | the same memo, one place |
| M36 | cross_file | release and repeat answers | last-reader release (`replay/readers.rs` `Closed::release`) and whole answers reused across requests (`readers::Evaluated`) | the same, private (project/api.txt:112-117) | RELOCATE | the same |
| M37 | cross_file, scheduler | when cross-file work is spread | on workers only for a large cohort: no kept store, more than one worker, at least 128 works, more than one rule group (`replay/batch.rs:766`) | the same rule (project/api.txt:110-111) | RELOCATE | the same |
| M38 | plan | where the file/cross-file cut is decided | `cut_of` partitions computed per program before dispatch (`F/partition.rs`; `CS/frontier.rs:22-60`) | the plan decides at load which steps run per file and what crosses (plan decision 1, plan/sheet.md:623) | RELOCATE | the same cut, owned by plan; perf row 7's memory gain rests on it |
| M39 | screen, operators | each operator's screening meaning | `Builder::step` switches over every step (`X/pair_summary.rs:1335-1622`) | operators' `Gate` and `StepSummary` carry the operator's part; the screen keeps its witness algebra (screen decision 1, screen/sheet.md:607) | RELOCATE | the same algebra, split by owner; whether every `Need`/`Domain` maps is the sheet's open claim (screen/sheet.md section 11) |
| M40 | screen, execute | the screen answering a rule itself | `exact_locations` feeds `publish_locations` (`CS/pairs.rs:371`; `X/check_session.rs:1305`) | kept (screen decision 2, screen/sheet.md:623) | RELOCATE | the same |
| M41 | execute, screen | rule applicability on a rejected file | skipped in the driver (`X/check_session.rs:1161-1171`) | stays in execute (screen decision 5) | RELOCATE | the same |
| M42 | language, languages | the per-file walk | `NumberedReader` opened and visited per file through one `dyn` (`X/check_session.rs:937-941`); go builds its walk in `ParseContract` and again for `link!` (languages/sheet.md:465) | one contract, `open` then `visit`, one `dyn` per file and per relation fill (language decisions 5, 6, 9; languages decision 1, languages/sheet.md:464) | RELOCATE | the numbered visit every language runs on the hot path, moved; go's second copy belongs to the contract that goes (owner: one language contract, never two) |
| M43 | tree, language | the tree's home | `l::NodeTable` in the language crate, reused per worker (`X/check_session.rs:850-851`) | `ryo_tree::FileTree` in domain/tree, one layout, no pool (tree decision 2; language decision 2) | RELOCATE | the same layout, moved |
| M44 | lint, sdk | report types across the edge | the SDK maps the executor's report into its own copies (about 700 lines; sdk/sheet.md:440) | the SDK re-exports lint's types (sdk decision 1) | RELOCATE | one mapping, lint's decode of M1's rows, as the SDK's today |
| M45 | benchmarks | the Tastemaker image's replay | through the executor's own driver (`capture.rs:3-4, 23`; benchmarks/sheet.md:478) | each capture replayed as SDK `lint` calls, byte-equal receipts on build 139 first (benchmarks decision 1) | RELOCATE | forced by the executor's removal; proved equal on build 139 before it goes |
| M46 | operators, execute, cross_file | the per-step CPU ledger (STEP-COSTS) | `ryo_values::profile`: `configure` opens the ledger file; `enter`/`leave` take a `ThreadTime` per step only once it is open (`values/src/profile.rs:83-135`), keyed per program and phase and by the operator's or stage's text name, with self CPU (profile.rs:56, :120-125); execute and cross_file time their stages through it too (`check_session/hosted.rs:163-166`, `check_session/project.rs:423-497`, `replay/batch.rs`). Dormant at build 139: `configure` is called nowhere since d93a15aab4, so every `enter` returns at profile.rs:84 | main's `NodeCounters` keyed by `OperatorName`, switched on by a listening subscriber (`count_nodes`, execution_runtime/.../file_pass/service.rs:234-236) and read through `FileBuffers::take_counters` | SUPERSEDED | dropped as its own concept (owner: "what is ledger why would you need that"; "who calls it"). per point: runs (every enter), CPU and self CPU, rows in and rows out; the ledger's per-program split, its cached-read exclusion and its same-node nesting rule are not kept (the ledger is dropped, decision 6) (domain/measure REQ-MEASURE-5: each crate's points, the clock's `self_cpu_ns` and the counts' METER rows, metered images only); its 46 enter/leave call sites are the first points; no `Profile` is injected; `take_counters` stays main's private contract and is not a second clock path; the gate is unaffected (profiling.md) |
| M47 | table, store | the columns of a table kept past its step | `Table::retained(names, tys, rows)`: columns of exactly `rows` room, not from the worker's pool (`finish.rs:218-221`), at seven sites: the frontier carry (`check_session/frontier.rs:129`), `Population::full` and `probe` (`finish/population.rs:418`, `:561`), contribution's gather (`finish/session/contribution.rs:368`), demand's edges (`finish/session/demand.rs:527`), subject scope (`finish/subject_scope.rs:170`) and the packet's transposed fill (`reader_run/packet.rs:572`) | one `write(&PreparedShape, RowCount)` taking pooled columns for every table, the five sites outside the store pooled (store/sheet.md:258, :594, "not measured") | REVERT | `Tables::write_retained` (store `Store::write_retained`) is build 139's `retained`, and the seven sites call it; pooling them is a later perf iteration |
| M48 | lint, programs | how a lint call's requests are admitted | twice: the SDK session's `admit` re-shapes each request into the executor's `RoundRequest` (`SDK/session/entry.rs:477-520`), per round in `epoch` (`:374-394`, the observation epoch counted even when the round is empty), and the executor's `Batch` admits it again (`Admission`, `CS/replay/batch.rs:88`; `prepare_rules`/`prepared_rule`, `:205-238`); bead ryo-fmx3.1.13.19: 16.6% of the check's call wall, the empty epoch 19 ms of Python start-up (perf row 6; trial-1/summary.txt:3) | one admission: lint loads once per call and the SDK's second admission goes (inbound/lint brief.md:12 and moves.tsv:10; domain/programs moves.tsv:41; programs sheet 5, row 6) | REVERT | one admission is a later perf iteration (owner: "sure whatever those look fine"). lint's use case moves `entry.rs`'s `admit` and `epoch` as they are (each request re-shaped, the epoch counted per round), and programs' `load` admits again as `Admission`/`prepare_rules` do (`batch.rs:88`, `:205-238`); nothing is credited for it: the Python start-up cells are held at build 139 (gate-outcome.md) |
| M49 | language, languages, execute | what one fill writes | every column of every row: the engine asks `Wanted::Whole` (`X/reader_run/packet.rs:210`, `:251`), refuses unequal column lengths (`:237-239`), and the columns writer pushes every column of each row (`L/domain/fillers/types.rs:283-288`); a key body (`fill_key`) runs only when the conformance kit's growth harness asks a declared key | the plan's `Demand` reached every fill body and the writer handed an undemanded column empty and stopped after one row under `Exists` (language REQ-LANGUAGE-4 as first drafted) | REVERT | no measurement and no owner ask carried it; perf row 3 is a loss build 139 carries, its fix is open (ryo-fmx3.1.16.13) and lands as a later perf iteration; the fill stays whole, `Demand` still reaches `Fillers::<relation>` and `filled`, a `FillItem` body takes none (language decision 12) |
| M50 | tree, execute, operators, store | the start and end probes and the attached children of a file | the executor's `FileVersion` lazies, built on the first ask per file: `by_start`/`by_end: RefCell<Option<Index>>` (`F/file_version.rs:20-21`, built at `X/finish.rs:1059-1068` by `Index::build`, its buffers in the thread-locals `IX_SCRATCH`/`IX_KEPT`, `X/finish.rs:3794-3797`), `roots`/`attached: OnceCell` read by `extra_roots` and `child_rows` (`F/file_version.rs:71-93`) | `ryo_tree::FileTree` holds them: `TreeRead::starting_at`/`ending_at` over `OnceLock<ryo_table::ColumnIndex>`, `child_rows`/`attached_roots` over `OnceLock<Vec<..>>`, the index buffers in the tree's `Mutex<IndexSpare>`, taken back by `writer` (tree decisions 11, 12) | RELOCATE | the same lazies, built once per file on the first ask, moved from executor FileVersion into ryo_tree FileTree; check G3 (allocator calls) |
| M51 | relations, language, languages, execute | indent-region, mention: catalog fill -> named relation of the owning language | both are catalog items (`crates/ryo/crates/relations/src/domain/catalog/service.rs:27`, `:69`, `baseline`), filled through the typed per-file fill; python alone fills `indent_region` and rust alone `mention`, every other language answers a `Not*` absence | python and rust each declare its relation as a named relation (`WalkUseCase::named_declarations()`, `Fillers::named`); the engine reads it on build 139's named path (`supplier.named(schemas, ..)`, read for the surviving programs only, partials kept apart, `X/check_session.rs:1320-1350`), no new mechanism (relations decision 8, outbound/language decision 1) | MOVE | owner (D2): '2. no fix it right now'. The catalog keeps 78 relations; the cells that measure the move are gate-outcome.md section 8.4's Ruff suppression on dagster (`noqa-ranges`, perf row 56) and the Tastemaker rules that read `mention` |

### 8.1 Where the fates are applied

Each REVERT is stated in every place that carries the mechanism:

1. The decision: sheet section 10 and summary (DECISIONS.md is regenerated by `checks/decisions.py`). Execute decision 5
   reads "packed answer rows as today, owned by store".
2. The listing lines that carry it: table, store, execute, project, operators, programs, plan, screen, scheduler, lint
   and
   language.
3. The work order: the briefs of those crates plus plan and relations, and the moves.tsv rows of execute, project,
   programs, plan and symbols.
4. PATTERN.md section 8, START.md, and `checks/dataflow_paths.py` (the probe reads `RuleAnswer::Rows { rows }`; the
   renumber step is internal to `cross_file`).
5. gate-outcome.md section 8.9, S1 ends with the narrowed spike (move, don't redesign).

M8, M12 and M14 meet in execute's `open`; the host tables cross as lint's `HostTables` (no
`ScanScratch::store`/`parts`);
`ReceiveUseCase::receive` takes the scratch shared because execute packs (M3).

1. The stub workspace and the composition probe (`idiomatic-sh-ryo-probe`) type-check cold with `-D warnings`: 0 errors,
   0 warnings.
2. `checks/dataflow.py`: 0 failures.

## 9. Dependency injection and measurement

None.

## 10. Decisions

Rows 1 and 2 change what a check answers, not how build 139 runs; rows 3 to 9 are designed contracts that build 139 does
not exercise (contracts are not dead code). None of them is counted as a mechanism.

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | plan decision 7: computed columns | typed, and checking continues; up to 694 mutant oracle rows change from accepted to refused | Accepted | ruled by the owner |
| 2 | validate decisions 5 and 6: refusal shape | the SDK prints 29 of 31 oracle refusals in validate's shape, proved equal in meaning | Accepted | ruled by the owner |
| 3 | project decision 5: cross_file's per-rule budget guard | `CrossFileRun.budget` (main's `ordinary/service.rs:34`) kept | Accepted | a designed contract |
| 4 | ryoql decision 4 | `check_parsed` kept, no caller in this build (M11) | Accepted | a designed contract |
| 5 | relations decision 4 | `capability_relation`, `is_declaring` kept | Accepted | a designed contract |
| 6 | corpus decision 4 | memory adapter and fakes kept | Accepted | a designed contract |
| 7 | benchmarks decision 4 | `ProfileUseCase`, `ProfileToolsPort` kept | Accepted | a designed contract |
| 8 | lint decision 2 | `rows` call for `query run` kept | Accepted | a designed contract |
| 9 | validate decision 2 | `Uncompilable` kept | Accepted | a designed contract |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| Answers as store tables (M1) | execute, store | a later perf iteration, measured on its own |
| The frozen prepared set shared by every worker (M8, M12, M14) | programs, execute, screen | the first later perf iteration; perf row 13's figures are a parked prototype's |
| One node for equal steps across catalogs (M9) | plan | a later perf iteration |
| One lowering per load (M9, M11) | programs | a later perf iteration |
| Pooling the seven retained-table sites (M47) | store | a later perf iteration |
| One admission (M48) | lint, programs | a later perf iteration (bead ryo-fmx3.1.13.19) |
| A fill narrowed by the plan's `Demand` (M49) | language, languages, execute | a later perf iteration (perf row 3, bead ryo-fmx3.1.16.13) |
| Whether every `Need`/`Domain` maps (M39) | screen | the screen sheet's open claim (screen/sheet.md section 11) |
