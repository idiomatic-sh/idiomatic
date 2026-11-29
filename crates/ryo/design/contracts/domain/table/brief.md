DECIDED (29 Nov, owner: "Accept all picks for now is good"): every decision below is the accepted pick; final when the owner audits the sheet
PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md): Pick 6: `Tables::write_filled(&mut self, &Self::Prepared, RowCount, &WordMap) -> Self::Writer` and the opaque value `tables/word_map/value.rs` (`WordMap::new`, `own`): the store translates a lent Symbol column through the file's map, as build 139's `fact_view` does.
RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; reconcile.md; sheet section "RECONCILE 29 Nov"): `Tables::renumber` takes `FileRenumbering<'_>` and `WordRenumbering<'_>`, two new named values in `tables/types.rs`.
MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md): build 139's mechanisms move behind the contract, never redesigned: M1 `Tables::Answers` and `answers`; M3, M4 `Packed` is build 139's `population::Block`, `pack` is `World::carry`, `lend` goes, `renumber` added; M47 (29 Nov) `Tables::write_retained`, build 139's `Table::retained` (exact room, no pool); M6 REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"): no `TableRead::column_into`; the keyed antijoin reads its keys by cursor. Each is stated in the sheet's decision (its MOVE line) and the listing.
# Work order: domain/table (bead ryo-fmx3.1.13.23.4.111)

```
BEAD: ryo-fmx3.1.13.23.5.4            WORKTREE: /workspaces/ryo-build/table   [changed: HANDOFF 29 Nov: was BEAD <id>, WORKTREE <the new branch's worktree>]
CRATE: crates/ryo/crates/domain/idiomatic-sh-ryo-table
1. MOVE (moves.tsv, 50 rows: 9 path-only, 3 signature, 17 rewritten, 4 restored-main, 5 from claude/spike-table-port, 12 left behind) [changed: REVIEW 29 Nov: D3: was 48 rows, 15 rewritten; store_factory/fixtures.rs and fixtures/contract.rs added]
   d98af47df8 .../executor/src/finish/table_port.rs 25-77 (variant C)   -> src/tables/interface.rs          from-branch: TablePort -> Tables, Column -> Cursor,
                                                                                                             no column_into (M6 REMOVED 29 Nov), Writer + TableFill, Packed/pack/renumber and Answers/answers (M1, M3, M4), TableFill { take, column }
   d98af47df8 table_port.rs RowNumber, ColumnName, Shape                 -> src/tables/types.rs, src/tables/shape/value.rs
   2a207464c  relations types.rs CellKind, Offset, Position, Half, Count; terms NameText; language facts CellWord;
              values rows RowCount                                        -> src/tables/types.rs             path-only
   2a207464c  relations Span -> ByteSpan; values ColumnIndex -> ColumnNumber; values RowsError -> TableError (private)   signature
   2a207464c  executor finish.rs:273-278 Table::col                       -> Shape::column_number (private)  rewritten
   f4ae3bd802 values rows/service_test.rs, operators tests/allocation.rs, operators distinct_rows/service_test.rs
                                                                          -> shape/value_test.rs, tests/allocations.rs, fixtures/contract.rs   restored-main (restated)
   98fd2fdee9 executor finish/table_store.rs 13-32 (CROSSED counters)     -> src/tables/fixtures/crossings.rs  from-branch, renamed per sheet 6e
   new        tables/fixtures.rs (mod lines only), fixtures/{contract,store}.rs (store.rs: CountingStore, the one fixture store), store_factory/{interface,types,fixtures}.rs, store_factory/fixtures/contract.rs [changed: REVIEW 29 Nov: D2, D3],
              ShapeColumn, module files, Cargo.toml, README.md, benches/performance.rs [changed: RECHECK 29 Nov: N53, N36: fixtures/allocations.rs gone (ryo_measure's CountingAllocator, settlement 4); the bench added]
   LEFT BEHIND values rows Table/RowIndex/column_in/push_row/rows.rs; executor finish.rs:100-292 (Ty, V, Names, Tys, Table, pools,
              PoolBudget, take_col), finish::distinct, fact_view.rs:1-175, recycle::rc      the layout and its pool: outbound/store's work order
2. BUILD TO api.txt (83 public lines above # NO LONGER PUBLIC: USE CASES 10, PORTS 73 (72 pub, 1 impl From), FACTORIES 0) [changed: REVIEW 29 Nov: J3: was "79 ... PORTS 69; the sheet's SURFACE note says 80"; recounted, sheet 5 and 5g say 83].
   The built crate's generated listing must equal it. Shape::column_number, TableError are pub(crate).
3. MAY IMPORT: no Ryo crate. Outside: none (std only). Dev: idiomatic-sh-ryo-measure ([changed: RECHECK-SHARED 29 Nov: O3: no feature: `CountingAllocator` is in the crate proper; was with features ["fixtures"]]) (`CountingAllocator`, the
   one counting allocator, settlement 4: tests/allocations.rs only), divan (the bench). Feature `fixtures` = [] (test-only).
   [changed: RECHECK 29 Nov: N53, N36: was "dev: none beyond std", with a counting allocator of this crate's own in fixtures/allocations.rs]
4. TESTS (tests.tsv, 25 rows): 5 restated (main's 2 row cases, main's allocation test, main's two distinct rows), 20 new
   (the tip's fact_view agreement case, the six NOCOPY cases of sheet 6e, contract_cases_on_the_fixture_store,
   gather/append/matching, the packed table, renumber, population, answers, write_retained, the store factory's case, the
   layout compile_fail, the store's run of the cases, the Tastemaker rule). The store's adapter runs every case of both
   fixtures/contract.rs files. [changed: REVIEW 29 Nov: I3: was 19 rows (6 restated, 13 new) with "pack/lend"; lend removed (M4),
   the MOVE 29 Nov calls and store_factory get cases (sheet 6e)]
5. PERF TO HOLD: no code of its own carries a gain; the listing is what rows 18, 22, 25, 30, 32, 37, 39, 42, 43, 54 depend on
   (sheet 7: Copy readers and cursors, room on write, TableFill by value, distinct per set, Packed for row 18).
   Bar-cell rule (gate-outcome.md, bead .135): no cell worse than build 139 beyond that cell's measured noise floor (build 139
   re-measured in the same window, medians of three passes, NF from nf139); an expected improvement that does not show is OWED.
   Gate cells it answers for (gate-nocopy.md G1-G4, PLAN 9): instructions per crate and in total no more than +0.2% against
   build 139 on fastapi, dagster, hono, ripgrep, root; peak at build 139 or better beyond noise; allocator calls no more than
   +0.5%; 0 test-only symbols in tm, vec, vec_ts, vec_rust. Build-139 cells (orientation only; the gate re-measures build 139):
   fastapi 2.19 CPU-s, dagster 19.89, django 8.89, pandas 10.93, tm one worker 22.618, start-up 317.9 ms, peak 267.3 MiB
   (fastapi) (gates.tsv:3); row 18: peak no more than 1,510.0 MiB, retained answer rows no more than 58,324,039 bytes.
   EXPECTED IMPROVEMENTS this crate carries (gate-outcome.md): variant C, -0.068% fastapi and -0.294% dagster Ir against build
   139 (spike-c.md:35-36; shows in G1); no column copies anywhere (M6 REMOVED 29 Nov: variant C's 119,471 `column_into` calls and 2,007,200 copied cells on dagster go, not timed; shows in the dagster CPU cell and G3 allocator calls, gate-outcome.md row "no column copies"; the narrowed spike, bead .121, prices the cursor read). [changed: REVIEW 29 Nov: F4: the cell that must show it added]
6. TASTEMAKER: crate-table, domain-table, internal-package-allowlist (table, allowed-packages = []);
   workspace rules no-default-trait-methods (includes table), static-domain-interfaces (dyn-allowed ryo_table::TableFill),
   test-only-features (idiomatic-sh-ryo-table/fixtures). no-cell-copies excludes this crate.
7. DONE WHEN:
   BUILDER (in the builder's worktree, against the generated stubs, BUILD.md section 2; these and only these finish the bead):  [changed: SCOPE-R1 29 Nov: S9: DONE WHEN split; the builder runs only the BUILDER half against the stubs]
      RUSTFLAGS=-Dwarnings cargo check -p idiomatic-sh-ryo-table --all-targets --all-features --offline   exits 0 with no warning
      cargo public-api -p idiomatic-sh-ryo-table -sss > /tmp/ryo_table.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_table /tmp/ryo_table.api   prints nothing (rustdoc JSON of the crate may stand in for the text; CONSIST 28 Nov: checks/listing-diff.py replaces the sorted diff, normalising paths, whitespace and the listing's notations)
      cargo nextest run -p idiomatic-sh-ryo-table --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      cargo test --doc -p idiomatic-sh-ryo-table --features fixtures --no-fail-fast   every test that reaches no generated stub body passes, none ignored; each test that fails panics at a stub's `todo!()` (a path under the stub workspace), and build-notes.md lists it by name as STUB-GAP
      tail -n +3 $SHEETS/domain/table/tests.tsv | awk -F'\t' '$4 ~ /idiomatic-sh-ryo-table/ {print $3}' | while read n; do grep -rqF "$n" crates/ryo/crates/domain/idiomatic-sh-ryo-table || echo "MISSING $n"; done   prints nothing
      cargo clippy -p idiomatic-sh-ryo-table --all-targets --features fixtures -- -D warnings   passes
   INTEGRATOR (bead .26 runs these in its per-layer check once this crate joins; the builder does not: they need real dependencies, the tree-built tm or images, domain/operators/trial.md:885):
      cargo nextest run -p idiomatic-sh-ryo-table --features fixtures   passes
      cargo test --doc -p idiomatic-sh-ryo-table --features fixtures   passes (the compile_fail doctests included)
      cargo tree -p idiomatic-sh-ryo-table -e normal --depth 1   lists no dependency
      (cd crates/ryo && tm check)   with the tree-built tm: no finding under crates/domain/idiomatic-sh-ryo-table
      git grep -n -E 'pub struct (RowIndex|FactColumn|ColumnsView)\b|fn lend' -- crates/ryo/crates   prints nothing
      for i in tm vec vec_ts vec_rust; do nm --defined-only "$OUTDIR/$i" | grep -cE 'Crossings|CountingStore|CountingAllocator'; done   prints 0 four times
      cd /workspaces/ryo-poc-evidence/next/build && for p in fastapi dagster hono ripgrep root; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 one-engine/scripts/price-root-split.py "$PRICE_COMPARE_TAG" || echo "BREACH $p"; done   prints no BREACH line: every CRATE line at least 1% of build 139's total, ryo_table included, within +0.2% (gate-nocopy.md G1; run by the integrator after the gate's step 1) [changed: REVIEW 29 Nov: I1, I4: the last two lines were prose ("price-root-split.py by crate ...") and a placeholder (OUTDIR); now commands with their expected output]
8. DO NOT: add a public item or a method not on api.txt; give an interface method a default body; carry From<Position> or
   From<ColumnNumber> for usize (not on api.txt); copy a column out of the store anywhere, the keyed antijoin included (M6 REMOVED 29 Nov) (no owned cell list
   outside the fill); make any trait dyn-callable beyond TableFill; put a pool, a layout or Vec<Vec<..>> in this crate;
   enable `fixtures` outside [dev-dependencies]; remove a contract.
9. PROFILE (profiling.md; PATTERN.md section 9; REVIEW-CHECKLIST.md N; locked spec profiling-beads/1-table.md)  [changed: PROFILING 29 Nov: new item]
   TAKES INSTRUMENTS: none: **takes no `I: Instruments`.** It holds no code that runs (contract concepts, no `service.rs`), so no point is placed here. Every point of the table contract is placed by its implementer, inside `ryo_store`'s code, named by `StorePoint` (bead .13). This file classifies each contract call so the store's points and the callers' "no point here" lines agree. (its once-per-file work is called by services that hold the kit, which place the point at the call)
   POINTS: none (no point of its own; see TAKES INSTRUMENTS)
   NOT MEASURED AT A POINT: each place below is per cell, per row, per element or per token (or has no work of its own); measured out of process by crate
      `Tables::read` (a reader is a pointer copy): none: per-cell
      `TableRead::cell`: none: per-cell
      `ColumnRead::at`: none: per-cell
      `TableRead::kind`, `TableRead::rows`: none: per-cell
      `TableRead::column` (the cursor): none: per-cell
      `TableRead::matching`: none: per-row
      `TableWrite::row`: none: per-row
      `WordMap::own` (one file word): none: per-token
   SWAPPABLE PARTS: swap the store as a whole (columnar, packed) -> already injected: `StoreFactory` at `new` (api.txt:99); a second store is a second `StoreFactory` at the edge
   OWNS: none (the `Crossings` counters stay test-only)
   BENCH: benches/performance.rs (divan, harness = false) through the crate's public values (no `new` takes a kit: the crate takes none): `shape/from`, `shape/columns`, `word_map/new`, `word_map/own` (the crate's own code), each at N and 4N columns or words printing ns-per-element, ns-per-element-4n, growth-percent; the contract's calls (`tables/*`, `store_factory/worker`) are benched by the store's bench through its implementer `Stores` [changed: RECHECK 29 Nov: N35, N36, I4: was "none of its own", so the DONE WHEN bench command had nothing to run and the crate's profile (N1, N2, N17, N18, N25-N27) had no binary]
   LANDING GATE: none (no per-step point)
   MAY IMPORT gains: nothing in [dependencies] (the crate takes no kit); dev only: idiomatic-sh-ryo-measure (CountingAllocator, item 3; no feature: it is in the crate proper) [changed: RECHECK-SHARED 29 Nov: O3: was with features ["fixtures"]]
   DO NOT: time, count or trace anything outside the injected kit; import ryo_profile; build a kit or a tool inside the crate; put a point inside a per-cell, per-row, per-element or per-token loop  [changed: OPT-IN 29 Nov: owner "they can turn it on if they want sure but the default must not be that": the real tools are `ryo_profile`'s (outbound/profile), was tools/profile_tools]
   DONE WHEN: (INTEGRATOR: bead .26 runs these once benchmarks (.25) has joined, since .25 builds `benchmark-collector profile --by-crate`; the builder runs none of them)  [changed: SCOPE-R1 29 Nov: S9]
   cargo bench -p idiomatic-sh-ryo-table --bench performance -- --sample-count 3   exits 0 and prints the three growth measures for each bench
   benchmark-collector profile crate:ryo_table --by-crate --observers all --out /tmp/ryo_table-profile   exits 0 and writes /tmp/ryo_table-profile/by-crate.json
   python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py static domain/table && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/profiling.py outputs /tmp/ryo_table-profile --crate ryo_table   prints nothing
DECIDED: DECISIONS.md 1.1, accepted 29 Nov (owner: accept all picks for now): logical words only, no layout in the interface
DECIDED: DECISIONS.md 1.2, accepted 29 Nov (owner: accept all picks for now): table is its own crate in domain
```

`$SHEETS` is `/workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts`. `$OUTDIR` is the image folder the gate's
`price-line-run.py REV OUTDIR ..` built (gate-nocopy.md step 1) and `$PRICE_COMPARE_TAG` that run's tag. Paths in moves.tsv are in
`/workspaces/idiomatic-public-benchmark` at the named revision, read with `git -C .. show "REV:PATH"`.
