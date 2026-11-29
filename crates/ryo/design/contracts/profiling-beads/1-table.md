# ryo-fmx3.1.13.23.4.166.1: domain/table

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Says what a table is (columns, their kinds, rows, cells), in logical words only; it holds no data and runs no code: the store implements it, every other crate reads it.
INJECTED TODAY: none. `table` has no service and no constructor (api.txt:143 "# none: an edge builds nothing here"); `tables/` and `store_factory/` are contract concepts the store implements. The store itself is already injected into its callers: `pub trait ryo_table::store_factory::interface::StoreFactory: Sync` (api.txt:99), handed in at `new` by execute (`ScanEnv::Stores`), project (`CrossFileUseCaseImpl<F>`) and operators (`FileBuffers::open`).

Decision for the crate: **takes no `I: Instruments`.** It holds no code that runs (contract concepts, no `service.rs`), so no point is placed here. Every point of the table contract is placed by its implementer, inside `ryo_store`'s code, named by `StorePoint` (bead .13). This file classifies each contract call so the store's points and the callers' "no point here" lines agree.

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Tables::prepare` | crates/ryo/crates/executor/src/finish.rs:142 | step (at prep) | point | `store.tables.prepare`, placed by the implementer (.13) / `tables/interface.rs` `Tables` | none | - |
| `Tables::write` (pooled columns) | crates/ryo/crates/executor/src/finish.rs:227 | table | point | `store.tables.write` (.13) / `Tables` | out: the room asked | L34, L35 |
| `Tables::write_retained` (exact room) | crates/ryo/crates/executor/src/finish.rs:218 | table kept past its step | point | `store.tables.write_retained` (.13) / `Tables` | out: the room asked | L34 |
| `Tables::write_filled` (the file's word map) | crates/ryo/crates/executor/src/reader_run/packet.rs:104 | filled table per file | point | `store.tables.write_filled` (.13) / `Tables` | out: the room asked | L25 |
| `Tables::distinct` | crates/ryo/crates/executor/src/finish.rs:3720 | set | point | `store.tables.distinct` (.13) / `Tables` | in: rows; out: rows kept | L13 |
| `Tables::release` | crates/ryo/crates/executor/src/finish.rs:258 | table | point | `store.tables.release` (.13) / `Tables` | in: rows released | L15, L35 |
| `Tables::pack` (`World::carry`) | crates/ryo/crates/executor/src/check_session/frontier.rs:304 | file per crossing | point | `store.tables.pack` (.13) / `Tables` | in: rows; out: rows packed | L33 |
| `Tables::renumber` (`CarriedBlock::receive`) | crates/ryo/crates/executor/src/finish/population.rs:629 | carried block, at the coordinator | point | `store.tables.renumber` (.13) / `Tables` | in: rows; out: rows | L33 |
| `Tables::population` | crates/ryo/crates/executor/src/finish/population.rs:374 | cross-file run input | point | `store.tables.population` (.13) / `Tables` | out: rows of the pieces | L39 |
| `Tables::answers` (`typed` per kept row) | crates/ryo/crates/executor/src/finish/answer.rs:293 | rule per file | point | `store.tables.answers` (.13) / `Tables` | in: located rows; out: answer rows | L31, L32, L43 |
| `Tables::read` (a reader is a pointer copy) | crates/ryo/crates/executor/src/finish/fact_view.rs:150 | table, and per cell (callers take a reader where they read a cell) | none: per-cell | `Tables::read`: no point in a pointer copy | - | - |
| `TableRead::cell` | crates/ryo/crates/executor/src/finish/fact_view.rs:160 | cell | none: per-cell | - | - | - |
| `ColumnRead::at` | crates/ryo/crates/executor/src/finish/fact_view.rs:30 | cell | none: per-cell | - | - | - |
| `TableRead::kind`, `TableRead::rows` | crates/ryo/crates/executor/src/finish/fact_view.rs:166 | cell (O(1) accessors read inside kernels' cell loops) | none: per-cell | - | - | - |
| `TableRead::column` (the cursor) | crates/ryo/crates/executor/src/finish/fact_view.rs:117 | column per set; the cursor itself is matched once and read per cell | none: per-cell | - (its translation phase is the next row) | - | - |
| lent-column translation inside `column`/`cell` (`cached`, once per lent Symbol column) | crates/ryo/crates/executor/src/finish/fact_view.rs:133 | lent column (once) | point | `store.reader.translate` (.13), entered inside the once-per-column translation only | in: cells translated | L25 |
| `TableRead::matching` | crates/ryo/crates/executor/src/finish.rs:3901 | probe key (one call per key of the other side) | none: per-row | - | - | L14 |
| the column index `matching` builds on first ask | crates/ryo/crates/executor/src/finish.rs:3847 | column per table (once) | point | `store.reader.index` (.13), entered inside the first-ask build only | in: rows indexed | L13, L14 |
| `TableWrite::row` | crates/ryo/crates/executor/src/finish.rs:279 | row | none: per-row | - | - | - |
| `TableWrite::column` (a whole given column) | crates/ryo/crates/executor/src/finish.rs:252 | column per set | point | `store.writer.column` (.13) / `TableWrite` | out: cells | - |
| `TableWrite::gather` | crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:215 | set | point | `store.writer.gather` (.13) / `TableWrite` | in: rows selected; out: rows appended | L13 |
| `TableWrite::append` | crates/ryo/crates/executor/src/finish/population.rs:139 | set | point | `store.writer.append` (.13) / `TableWrite` | in: rows; out: rows appended | - |
| `TableWrite::finish` | crates/ryo/crates/executor/src/finish.rs:148 | table | point | `store.writer.finish` (.13) / `TableWrite` | out: rows | - |
| `TableFill::take` (the fill's spare) | crates/ryo/crates/executor/src/reader_run/packet.rs:231 | filled column | point | `store.fill.take` (.13) / `TableFill` | none | L27 |
| `TableFill::column` (adopted, no copy) | crates/ryo/crates/language/src/domain/facts/types.rs:265 | filled column | point | `store.fill.column` (.13) / `TableFill` | out: cells | L27 |
| `StoreFactory::worker` (the worker's share) | crates/ryo/crates/executor/src/finish.rs:175 | job per worker | point | `store.factory.worker` (.13) / `store_factory/interface.rs` `StoreFactory` | none | L35 |
| `Shape::column_number` (the one refusal) | crates/ryo/crates/executor/src/finish.rs:276 | step (at prep) | point | at its caller's prepare point (operators' point type, its bead): a value, it holds no kit | none | - |
| `WordMap::new` (the base words' run numbers) | crates/ryo/crates/executor/src/reader_run/packet.rs:110 | file | point | at its caller's per-file fill point (execute's point type, its bead): a value, it holds no kit | none | L25 |
| `WordMap::own` (one file word) | crates/ryo/crates/executor/src/reader_run/packet.rs:116 | token (one per file word) | none: per-token | - | - | L25 |
| swap the store as a whole (columnar, packed) | crates/ryo/crates/executor/src/finish.rs:172 | job per worker | inject (swappable) | already injected: `StoreFactory` at `new` (api.txt:99); a second store is a second `StoreFactory` at the edge | - | L31, L32, L33, L34, L35 |

No-point lines for the sheet (rule 4): `Tables::read`, `TableRead::{cell, kind, rows, column}` and `ColumnRead::at` are per cell; `TableRead::matching` and `TableWrite::row` are per row; `WordMap::own` is per token. No point inside them; the translation and the index build they trigger once per column carry the points.

## Constructors after
none: the crate has no constructor and gains none (`Shape::from`, `WordMap::new` are values' checked constructions and take no kit).

## Traits added
none. `Tables`, `TableRead`, `ColumnRead`, `TableWrite`, `TableFill` and `StoreFactory` keep every line; no trait gains an `Instruments` bound or a method (the store's kit is its own field, given at `Stores::new`, .13).

## Composition (the edge)
Nothing of this crate is composed: it builds nothing. The edge composes the implementer (bead .13):
```rust
let stores = ryo_store::Stores::new(ryo_measure::Kit::all_off());          // product and every gate image
let stores = ryo_store::Stores::new(kit.clone());                            // *_metered: kit = Kit::all_off().with_clock(..).with_allocations(..).with_counts(..), tools from tools/profile_tools
```

## Points (the crate's point type, api.txt form)
none: no `TablePoint`. The contract's points are `ryo_store::domain::tables::types::StorePoint` (bead .13), named `store.<concept>.<point>`.

## Landing-gate lines
none of its own (no seam is added to this crate). The store's per-step points carry theirs (.13).

## Removed profiling code
- profiling.md:413 (section 6.2, row `domain/table`): METERED `Tables` (per step), `StoreFactory` (`wrap(Store)`, per worker); UNMETERED `TableRead`, `ColumnRead` (PerCell), `TableWrite`, `TableFill` (Lent); BENCH `tables/write`, `tables/read`, `tables/pack`, `store_factory/open`. Gone under B: no `#[ryo_measure::metered]`/`#[ryo_measure::unmetered(..)]` attribute on any trait here, no `Metered<T, M>` impl line on api.txt, no `metered_*_reports_every_method` row in tests.tsv, no `idiomatic-sh-ryo-measure` in MAY IMPORT.
- profiling.md:155 (`no-meter-per-cell` naming `TableRead`, `ColumnRead`, `Cells`, `RowWriter`): superseded by B rule 4 (the sheet's no-point lines above) and `no-local-timing`.
- profiling.md:115 (`impl From<ryo_table::RowCount> for ryo_measure::LedgerRows`): the ledger is dropped (B rule 8), so table never imports measure.
- CONFLICT, not removed here: `src/tables/fixtures/allocations.rs` `CountingAllocator` and `AllocationCount::during` (sheet.md:550-553; moves.tsv row 36; tests.tsv `contract_cases_on_the_fixture_store`; brief.md:57). Under `no-local-timing` an allocator counter in an engine crate belongs in the kit, and the amended `domain/measure` holds only contracts and Off types, so the real counter is a `tools/profile_tools` adapter, which `instruments-composed-at-edge` bars from every engine crate. Pick: the one allocation counter lives in `tools/profile_tools`, and the rule allows it as a dev-dependency of a crate's `tests/allocations.rs` binary only (its `[dependencies]` stay free of it). Without that allowance the allocation contract tests (PATTERN.md section 8 layer 4) cannot run.  [superseded: RECHECK-SHARED 29 Nov: settlement 4, then RECHECK-SHARED 29 Nov (O3): the one counting allocator is `ryo_measure::allocations::counting_allocator::value::CountingAllocator`, in ryo_measure proper; this pick (the counter in tools/profile_tools) is withdrawn]
- Kept, not profiling: `Crossings` and `CountingStore` (`src/tables/fixtures/{crossings,store}.rs`, test-only feature `fixtures`) count contract crossings for the NOCOPY proof; they time nothing.

## Done when
- `git grep -n -E 'Instruments|ryo_measure|Instant::now|cpu_time|tracing::' -- crates/ryo/crates/domain/idiomatic-sh-ryo-table`   prints nothing
- `cargo tree -p idiomatic-sh-ryo-table -e normal --depth 1`   lists no Ryo crate and no `profile_tools` (unchanged)
- `cargo public-api -p idiomatic-sh-ryo-table -sss > /tmp/ryo_table.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_table /tmp/ryo_table.api`   prints nothing (no line added by this bead)
- `(cd crates/ryo && tm check)` with the tree-built tm: no finding under `crates/domain/idiomatic-sh-ryo-table` from the rules that hold this crate: `no-local-timing` (fixtures included, once the allocation-counter pick above lands), `instruments-composed-at-edge` (no `profile_tools` in `[dependencies]`), `service-takes-instruments` (holds: the crate has no `<Concept>Service::new`)
- the store's `store_enters_every_point` test (.13) passes, so every `point` row above is entered by the implementer
- gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo` (the store's kit is `AllOff` there)

## Not checked
- The call frequency of `TableRead::kind`, `rows` and `column` at every caller (classed per cell from the store's own note "any time, even per cell" and the kernels' loop shape, not traced call by call).
- Whether `outbound/store/api.txt` carries `write_filled` (the table listing has it at api.txt:71; the store listing's impl lines read at 15:10 do not).
- The real tool type names in `tools/profile_tools` (the measuring line names the slots only).
