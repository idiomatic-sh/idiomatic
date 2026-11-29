# domain/table: re-review against REVIEW-CHECKLIST.md (bead ryo-fmx3.1.13.23.4.141, 29 Nov)

Read: REVIEW-CHECKLIST.md, PATTERN.md, mechanisms.md (M1, M3, M4, M5, M6, M47), checks/review-prechecks.md, dataflow.md,
dataflow.dot, leaks.md, gate-outcome.md, stub-compile.md, tm-violations.md, tm-entries.md, perf-gains.tsv, and this crate's
api.txt, sheet.md, summary.md, brief.md, moves.tsv, tests.tsv; build 139 code at 2a207464c (population.rs, frontier.rs).
The spike files (spike*.md, scope*.md) were not touched: a measurement spike on this contract is running.

Scripts run from the contracts folder, before and after the revision: check-plain, check-types, check-quotes, check-graph,
check-di, check-files, check-workorders, check-ledger, coverage, tests-coverage, leaks, dataflow, decisions. Before: one
table line, check-workorders `brief.md:53` (I1). After: no table line from any of them. (Lines they print for other crates
are not this crate's: check-di's operators/execute, check-files' benchmarks/sdk, check-workorders' store, dataflow's path a
`workers_to_start`, decisions' outbound/store numbering.) Not run, as the brief says: stub-workspace.py and cargo.
**A4, A5, B4, I5 and K3 are judged from the last stub compile and probe on record**: dataflow.md's status line (generated
29 Nov 04:04, after this listing's last public change at 03:03: "the probe 0 errors, 0 warnings") and stub-compile.md
(0 errors, 0 warnings). This revision changed no public line of api.txt (it moved two removed lines inside NO LONGER
PUBLIC, which the stub generator skips: it writes only lines carrying `  -- SURFACE private:`), so the reconcile pass's
re-run is expected to agree.

## A1..L4

| Check | Before | Fix | After |
|---|---|---|---|
| A1 three sections then NO LONGER PUBLIC | PASS: api.txt:44 USE CASES, :56 PORTS, :132 FACTORIES, :141 NO LONGER PUBLIC | - | PASS |
| A2 use cases one trait one method; nothing else public but reachable types | PASS: no use-case trait (a contract crate); USE CASES holds only the five shared cell words other crates' public signatures name (`ByteSpan`, `Half`, `NameText`, `Offset`, `Position`; 141 uses on other listings), one definition each (B3), as domain/tree, symbols, relations lay theirs out | - | PASS |
| A3 ports declared by the user or a shared crate the sheet names | PASS: `Tables`, its handles and `StoreFactory` are used by operators, execute, project, screen, lint, language; sheet 5j and the SURFACE paragraph (sheet:446) name them | - | PASS |
| A4 an implementer has everything public | PASS (last stub compile: `impl ryo_table::Tables for ryo_store::Store`, `Stores: StoreFactory` type-check; probe 0/0, dataflow.md:3) | - | PASS (same; reconcile re-runs) |
| A5 everything else private with a reason | FAIL: api.txt:143-144 put the removed trait methods `lend` and `column_into` under "SURFACE: private now, still in the crate" | moved under the NOCOPY "left the contract" note, tagged (api.txt:148-150) | PASS |
| A6 one factory per adapter, edges call them | PASS: no factory (api.txt:133 "none") | - | PASS |
| A7 built API equals api.txt | PASS: brief DONE WHEN line 1, listing-diff.py | - | PASS |
| B1 no Option | PASS: check-plain 0 | - | PASS |
| B2 no bare primitives | PASS: check-plain 0 (`renumber`'s maps are `&[CellWord]`, build 139's `&[u32]` typed) | - | PASS |
| B3 one definition per concept | PASS: check-types 0 defined twice | (one fixture store, see D3) | PASS |
| B4 enums list variants, structs fields | PASS (stub compile; `CellKind` six variants, api.txt:101-107) | - | PASS |
| B5 no layout word | PASS: rows, columns and cells are this crate's logical vocabulary (sheet 1, decision 1); no `cols`, `Vec<Vec<u64>>` or `Vec<u64>`; the one owned list is the fill's `Vec<CellWord>` (PATTERN.md 8) | - | PASS |
| C1 long-lived deps through new | PASS: no service; `StoreFactory` is what services take at `new` (sheet 5j) | - | PASS |
| C2 no method takes/returns the worker's store | PASS: check-di 0 for table; `StoreFactory::worker -> Self::Store` is the factory itself, the one maker PATTERN.md rule 3 names | - | PASS |
| C3 methods take only what they act on | PASS: every `Tables` call takes a table, a shape, a packed table or a room | - | PASS |
| C4 generic parameters; env trait past three | PASS: no service | - | PASS |
| C5 dyn only per call or file | PASS: `TableFill` alone (`static-domain-interfaces` dyn-allowed, tm-entries.md:325) | - | PASS |
| C6 only edges name concrete types | PASS: no concrete implementation here | - | PASS |
| C7 a fixture in a few lines; a test through fakes | PASS: `CountingStore` (moves.tsv; tests.tsv `contract_cases_on_the_fixture_store`) | - | PASS |
| D1 spec matches namespace | PASS: tm-entries.md:24 `domain-table`, `idiomatic.arch/domain` | - | PASS |
| D2 primitive file names | PASS: check-files 0 for table | the 5t tree now lists the three fixture files moves.tsv makes, `fixtures.rs` mod lines only (sheet:401) | PASS (check-files 0) |
| D3 one trait in interface.rs, service.rs, no I/O | FAIL: `store_factory/` is a contract concept (tm-entries.md:24 `contracts = ["tables", "store_factory"]`), and `concept@0.2.0` `is-contract` asks `fixtures.rs` + `fixtures/contract.rs` (tm-entries.md:317); sheet 5t, moves.tsv and tests.tsv had neither | `store_factory/fixtures.rs` + `fixtures/contract.rs` with case `each_worker_store_runs_the_table_cases`: sheet 5t (:401), 5j (:434), 6e; moves.tsv +2 rows; tests.tsv +1 row; brief 1 and 4 | PASS |
| D4 length; no catch-all | PASS | - | PASS |
| D5 imports; IMPORTS = MAY IMPORT | PASS: check-graph 0; sheet:683 `IMPORTS: none`, brief 3 "no Ryo crate" | - | PASS |
| E1 no open tm-violations row | PASS: V10, V55, V60 FIXED (tm-violations.md:90, :135, :140) | - | PASS |
| E2 crate-table and spec entry at the new path | PASS: tm-entries.md:23-24 | - | PASS |
| E3 old-path rules re-pointed | PASS: `no-default-trait-methods` covers the table path (tm-entries.md:234) | - | PASS |
| E4 relied-on new rules drafted | PASS: `static-domain-interfaces` :325, `no-cell-copies` :387 (excludes table), `test-only-features` :388 | - | PASS |
| F1 each live gain names a keeping item | FAIL: sheet 7 said no perf-gains row names domain/table (row 18 does) and row 18 "has no line here yet"; row 23, which api.txt:62 says rests on the listing, had no row | sheet 7 (:596, :601-602): row 18 kept by `Answers`/`answers` and `Packed`/`pack`/`renumber`; row 23 by `population`; 5s S3 note (:351) | PASS |
| F2 hot data stays in the store | PASS: `Reader<'t>: Copy`, `ColumnRead: Copy`, `Table: Clone` a handle, no `column_into` (api.txt:59, :81, :58, :150) | - | PASS |
| F3 allocation and crossing tests where hot data is touched | FAIL: `pack`, `renumber`, `population`, `answers`, `write_retained` (MOVE 29 Nov) had no case; the crossing counters still listed `lend` | five cases in tests.tsv and sheet 6e (:582); `Crossings` counts the new calls (:555) | PASS |
| F4 PERF TO HOLD: gate cells, bar-cell rule, G1, assigned improvements with cells | FAIL: brief 5 gave "no column copies" (gate-outcome.md:169) with no cell to show it | brief:42 names the dagster CPU cell and G3 | PASS |
| G1 benchmarks still build and measure the same | PASS: benchmarks sheet:5, no bench names a `ryo_table` type; sheet 8c | - | PASS |
| G2 stderr keys and tracing events kept | PASS: the crate emits none | - | PASS |
| H1 Owns is one thing | PASS: sheet:13 "What a table is, in logical words only" | - | PASS |
| H2 each lever changeable inside the crate | PASS: no lever of its own (sheet 7 aim 3) | - | PASS |
| I1 no open choice; DONE WHEN starts with a command | FAIL: brief.md:53 "price-root-split.py by crate ..." (check-workorders) | a command (brief:56) | PASS (check-workorders 0) |
| I2 moves.tsv covers every file | PASS: coverage.py 0 failures | - | PASS (re-run after the +2 rows: 0) |
| I3 tests.tsv carries every old test; adapters' contract tests | FAIL: row 19 tested `lend` (removed, M4); no case for the MOVE 29 Nov calls or for the `StoreFactory` contract | row 19 rewritten; 5 rows added (25 rows: 5 restated, 20 new); tests-coverage 0 | PASS |
| I4 every DONE WHEN runs as written | FAIL: `OUTDIR` placeholder (brief:52); the name check (brief:47) would print MISSING for row 6 (`allocation::operators::...`) and the doctest rows; the prose line 53 | `$OUTDIR` and `$PRICE_COMPARE_TAG` defined under the order; tests.tsv rows 6, 9, 20 say where the name string sits | PASS |
| I5 the contracts compile together | PASS (last stub compile 0/0) | - | PASS (reconcile re-runs) |
| J1 quotes match the code | PASS: check-quotes 0 | - | PASS |
| J2 ledger, no trait without a fate | PASS: check-ledger 0 | - | PASS |
| J3 summary matches the listing | FAIL: summary showed `lend`, no `renumber`/`population`/`Answers`/`answers`/`write_retained`, `Packed` without `'static`, `Shape::column_number` as public, "over 12 calls ... still to write"; the sheet's 5a block, counts (54/70/80/79, 20/22 re-exports) and 6e/9 named `lend` | summary PORTS block, promise 5, enforcement rows; sheet 5 (:53), 5a (:90), 5g (:310), SURFACE (:446), 5u (:423), 9 (:694); brief 2 | PASS |
| K1 dataflow.dot matches the listing | PASS: dataflow.dot:241-247 one node per port (`Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill`, `StoreFactory`); :728-733 the handle and `Store: Tables` edges; :598-605 the store's implements edges | - | PASS |
| K2 dataflow.py passes | PASS: 0 failures for table | - | PASS |
| K3 composition probe type-checks | PASS (dataflow.md:3, probe 0 errors 0 warnings) | - | PASS (reconcile re-runs) |
| L1 no language concept | PASS: leaks.py 0 | - | PASS |
| L2 no rule or linter concept | PASS: leaks.py 0 | - | PASS |
| L3 no hard-coded relation or kind | PASS: `CellKind` is the six cell kinds of every table, no relation name | - | PASS |
| L4 packs only under tools/ and languages/ | PASS: leaks.py, check-graph 0 | - | PASS |

**Fails before: 9** (A5, D3, F1, F3, F4, I1, I3, I4, J3). **Fails after: 0**, with A4, A5, B4, I5, K3 resting on the last
stub compile and probe until the reconcile pass re-runs them.

## Needs other crates (for the reconcile pass; not edited here)

1. **outbound/store**: sheet.md:344 ("`PackedTable`, `pack`, `lend`") and summary.md:102 ("with `pack`/`lend` inside the same
   image") still describe `lend` (removed, mechanisms.md M4). The store's tests.tsv should run the new case file too: every
   case of `ryo_table` `store_factory/fixtures/contract.rs` (`each_worker_store_runs_the_table_cases`) over `ryo_store::Stores`,
   beside its run of `tables/fixtures/contract.rs`.
2. **perf-gains.tsv** row 18 `depends_on_in_the_interface` still says "lend priced at +0.200%" and names only `Packed`/`pack`;
   it should name `Tables::Answers` + `Tables::answers` (M1) and `pack`/`renumber` (M3, M4). Row 23 should name
   `Tables::population` (dataflow.md D2, M5) beside project's carrier.
3. **checks/dataflow_paths.py:189** (copied into dataflow.md:11) and **checks/dataflow.py:543** say carried tables cross
   "packed (`Tables::pack`, `lend`)"; now `pack` then `renumber`.
4. **tm-entries.md:24** `domain-table` description says "each concept an interface and its service"; both concepts are
   contracts: interface plus `fixtures/contract.rs`, no service.
5. **checks/crate-map-from-moves.py**: moves.tsv gained two rows (new files, no build-139 source), so the gate's crate map
   digest is stale; re-run it before `price-root-split.py` (gate-nocopy.md step 3).
6. The reconcile pass's stub compile and probe (A4, A5, B4, I5, K3).

## Owner questions

None. Two judgement calls made from the rules, for the record: (a) `renumber` keeps build 139's two positional maps
(`files`, `words`) as two `&[CellWord]` parameters rather than a new named type (move, don't redesign; no bare primitive
left); (b) the five shared cell words stay in USE CASES, as the other domain crates file theirs.
