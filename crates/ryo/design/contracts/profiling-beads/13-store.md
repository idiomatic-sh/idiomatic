# ryo-fmx3.1.13.23.4.166.13: outbound/store

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Owns the run's tables in memory: where their cells sit and the pool their columns come from are one concern here, because the pool is a pool of columns.
INJECTED TODAY: none. `pub fn ryo_store::Stores::new() -> ryo_store::Stores` (api.txt:127) takes nothing; `pub fn ryo_store::Stores::worker(&self, ryo_table::WorkerShare) -> ryo_store::Store` (api.txt:64) opens each worker's `Store` from it. The store is itself injected into execute, project and operators as `ryo_table::StoreFactory` (bead .1).

Decision for the crate: **`Stores::new` takes `I: ryo_measure::Instruments`** and keeps it; `worker` clones it into each worker's `Store<I>`; `Store::write*`/`population` clone it into each table's private inner and each writer, so the phases a `Copy` reader triggers once per column (translation, the first-ask index, the population's postings) reach the kit through the table they read. With `AllOff` every slot is zero-sized, so no type grows and every call compiles away. `PackedTable`, `AnswerRows`, `WorkerColumn` and `PreparedShape` hold no kit: they are read per cell and start no phase.

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `StoreFactory::worker` (the worker's share, `PoolBudget::for_workers`) | crates/ryo/crates/executor/src/finish.rs:175 | job per worker | point | `store.factory.worker` / `ryo_table::StoreFactory` | none | L35 |
| `Tables::prepare` (the shared `(Names, Tys)`) | crates/ryo/crates/executor/src/finish.rs:142 | step | point | `store.tables.prepare` / `ryo_table::Tables` | none | - |
| `Tables::write` (`Table::with_rows`) | crates/ryo/crates/executor/src/finish.rs:227 | table | point | `store.tables.write` / `Tables` | out: the room asked | L34, L35 |
| `Tables::write_retained` (`Table::retained`) | crates/ryo/crates/executor/src/finish.rs:218 | table kept past its step | point | `store.tables.write_retained` / `Tables` | out: the room asked | L34 |
| `Tables::write_filled` (the word map handed once per file) | crates/ryo/crates/executor/src/reader_run/packet.rs:104 | filled table per file | point | `store.tables.write_filled` / `Tables` | out: the room asked | L25 |
| `Tables::distinct` (`finish::distinct`) | crates/ryo/crates/executor/src/finish.rs:3720 | set | point | `store.tables.distinct` / `Tables` | in: rows; out: rows kept | L13 |
| `Tables::release` (`Table::release`, columns back to the pool) | crates/ryo/crates/executor/src/finish.rs:258 | table | point | `store.tables.release` / `Tables` | in: rows released | L15, L35 |
| `Tables::pack` (`World::carry`) | crates/ryo/crates/executor/src/check_session/frontier.rs:304 | file per crossing, in the worker | point | `store.tables.pack` / `Tables` | in: rows; out: rows packed | L33 |
| `Tables::renumber` (`CarriedBlock::receive`) | crates/ryo/crates/executor/src/finish/population.rs:629 | carried block, at the coordinator | point | `store.tables.renumber` / `Tables` | in: rows; out: rows | L33 |
| `Tables::population` (`Population` over the packed pieces) | crates/ryo/crates/executor/src/finish/population.rs:374 | cross-file run input | point | `store.tables.population` / `Tables` | out: rows of the pieces | L39 |
| `Tables::answers` (`typed` per kept row, the answer words) | crates/ryo/crates/executor/src/finish/answer.rs:293 | rule per file | point | `store.tables.answers` / `Tables` | in: located rows; out: answer rows | L31, L32, L43 |
| the answer words behind their lock (`answer::Words`) | crates/ryo/crates/executor/src/finish/answer.rs:18 | answer row (one insert per Symbol cell typed) | none: per-row | - (inside `store.tables.answers`) | - | L32 |
| `Tables::read` (`WorkerReader`, a pointer copy) | crates/ryo/crates/executor/src/finish/fact_view.rs:150 | table, and per cell | none: per-cell | - | - | - |
| `WorkerReader::cell` | crates/ryo/crates/executor/src/finish/fact_view.rs:160 | cell | none: per-cell | - | - | - |
| `WorkerColumn::at` | crates/ryo/crates/executor/src/finish/fact_view.rs:30 | cell | none: per-cell | - | - | - |
| `WorkerReader::kind`, `WorkerReader::rows` | crates/ryo/crates/executor/src/finish/fact_view.rs:166 | cell (O(1) accessors in kernels' cell loops) | none: per-cell | - | - | - |
| `WorkerReader::column` (the cursor, matched once per column) | crates/ryo/crates/executor/src/finish/fact_view.rs:117 | column per set, read per cell | none: per-cell | - (its translation phase is the next row) | - | - |
| lent Symbol column translated through the word cache (`cached`, once per column; `cell` after enough reads) | crates/ryo/crates/executor/src/finish/fact_view.rs:133 | lent column (once) | point | `store.reader.translate`, entered inside the `get_or_init` only | in: cells translated | L25 |
| `WorkerReader::matching` (`Index::get`) | crates/ryo/crates/executor/src/finish.rs:3901 | probe key | none: per-row | - | - | L14 |
| the column index built on first `matching` (`Index::build_column`) | crates/ryo/crates/executor/src/finish.rs:3847 | column per table (once) | point | `store.reader.index`, entered inside the first-ask build only | in: rows indexed | L13, L14 |
| a population's postings, built on first probe (`matching_rows`' `offsets.get_or_init`) | crates/ryo/crates/executor/src/finish/population.rs:449 | column per population (once) | point | `store.population.postings`, inside the `get_or_init` only | in: rows posted | L39 |
| a population's whole form, made on first ask (`Population::full`) | crates/ryo/crates/executor/src/finish/population.rs:415 | population (once) | point | `store.population.full` | in: piece rows; out: rows | L39 |
| `WorkerWriter::row` (`Table::push_row`) | crates/ryo/crates/executor/src/finish.rs:279 | row | none: per-row | - | - | - |
| `WorkerWriter::column(&[CellWord])` (`push_const_col`) | crates/ryo/crates/executor/src/finish.rs:252 | column per set | point | `store.writer.column` / `TableWrite` | out: cells | - |
| `WorkerWriter::gather` | crates/ryo/crates/executor/src/finish/antijoin_kernel.rs:215 | set | point | `store.writer.gather` / `TableWrite` | in: rows selected; out: rows appended | L13 |
| `WorkerWriter::append` | crates/ryo/crates/executor/src/finish/population.rs:139 | set | point | `store.writer.append` / `TableWrite` | in: rows; out: rows appended | - |
| `WorkerWriter::finish` | crates/ryo/crates/executor/src/finish.rs:148 | table | point | `store.writer.finish` / `TableWrite` | out: rows | - |
| `WorkerWriter::take` (the shape's spare, `Packet::spare`) | crates/ryo/crates/executor/src/reader_run/packet.rs:231 | filled column | point | `store.fill.take` / `TableFill` | none | L27 |
| `WorkerWriter::column(Vec<CellWord>)` (adopted, no copy) | crates/ryo/crates/language/src/domain/facts/types.rs:265 | filled column | point | `store.fill.column` / `TableFill` | out: cells | L27 |
| the column pool by size class (`take_col`) | crates/ryo/crates/executor/src/finish.rs:192 | column taken (inside `write`, `write_retained` is unpooled) | point | `store.pool.take` | in: cells asked; out: cells reused (0 on a miss) | L34, L35 |
| the pool's give-back with its 1/16 cap and share check | crates/ryo/crates/executor/src/finish.rs:265 | column given back (inside `release` and `Drop`) | point | measured by `store.tables.release`, which encloses every give-back of the table (a `Drop` outside `release` is measured out of process only) | none | L35 |
| the column-list pool and shared-table recycling (`take_cols`, `rc`, `recycle`) | crates/ryo/crates/executor/src/finish/recycle.rs:76 | table (inside `write` and `release`) | point | measured by `store.tables.write` and `store.tables.release`, which enclose it whole | none | L35 |
| swap the store as a whole (columnar, packed, another pool policy) | crates/ryo/crates/executor/src/finish.rs:172 | job per worker | inject (swappable) | already injected: `Stores` is the `ryo_table::StoreFactory` the edge hands to execute, project and operators at `new` | - | L31, L32, L33, L34, L35 |

No-point lines for the sheet (rule 4): `read`, `cell`, `at`, `kind`, `rows` and the cursor are per cell; `matching`, `row` and the answer-word insert are per row. The three once-per-column phases they can trigger carry the points.

The pool is not injected on its own: it is thread-local today (decision 3, "as today's measured code"), and the levers on it (L34, L35) land inside this crate with no listing change (levers.md L31-L35), so a second policy is a second store behind the same `StoreFactory`. Move, don't redesign.  [superseded: RECHECK-SHARED 29 Nov: decision 4 of the coordinator (PATTERN.md section 9 rule 5 names a pool): the column pool is injected through `Stores::new(P, I)`, `P: ColumnPool` (`take`, `give`), build 139's thread-local size-class pool `ColumnPoolService` its one implementation; the mechanism moves as it is, behind the seam]

## Constructors after
```
pub fn ryo_store::Stores::new<I: ryo_measure::Instruments>(I) -> ryo_store::Stores<I>  [changed: PROFILING-DI 29 Nov: was `pub fn ryo_store::Stores::new() -> ryo_store::Stores`; the kit, kept, cloned into each worker's `Store<I>` by `worker`; the edges hand `Kit::all_off()` (product, gate) or the real kit (`*_metered`)]  [superseded: RECHECK-SHARED 29 Nov: N52: `pub fn ryo_store::Stores::new(P, I) -> ryo_store::Stores<P, I> where P: ColumnPool, I: Instruments`; every store type names the pool `P` beside the kit (outbound/store api.txt)]
pub fn ryo_store::Stores::worker(&self, ryo_table::WorkerShare) -> ryo_store::Store<I>  [changed: PROFILING-DI 29 Nov: was `-> ryo_store::Store`; the worker's store holds a clone of the kit]
pub type ryo_store::Stores::Store = ryo_store::Store<I>  [changed: PROFILING-DI 29 Nov: was `ryo_store::Store`]
pub struct ryo_store::Stores<I>  [changed: PROFILING-DI 29 Nov: the kit is its one new private field; Send + Sync as `I` is]
pub struct ryo_store::Store<I>  [changed: PROFILING-DI 29 Nov: holds a clone of the kit; still not Send]
pub struct ryo_store::WorkerTable<I>  [changed: PROFILING-DI 29 Nov: the table's private inner holds a clone of the kit, so a reader's once-per-column phases reach it]
pub struct ryo_store::WorkerReader<'t, I>  [changed: PROFILING-DI 29 Nov: still one pointer to the table's inner, still Copy; it reads the kit there and holds none of its own]
pub struct ryo_store::WorkerWriter<I>  [changed: PROFILING-DI 29 Nov: holds a clone of the kit for its points]
```
Every `impl` line naming these types gains `<I: ryo_measure::Instruments>`; the associated types follow (`Table = ryo_store::WorkerTable<I>`, `Reader<'t> = ryo_store::WorkerReader<'t, I>`, `Writer = ryo_store::WorkerWriter<I>`). `PackedTable`, `AnswerRows`, `WorkerColumn<'c>`, `PreparedShape` are unchanged.

## Traits added
none. The store implements the table's traits and adds no trait of its own (summary.md).

## Composition (the edge)
```rust
// product and every gate image (SDK `Linter::new`, the command line)
let instruments = ryo_measure::Kit::all_off();
let stores = ryo_store::Stores::new(instruments.clone());
// *_metered images: the real tools are tools/profile_tools adapters, named only in the edges
let instruments = ryo_measure::Kit::all_off().with_clock(clock).with_allocations(allocations).with_counts(counts);
let stores = ryo_store::Stores::new(instruments.clone());
// then, as today, `stores.clone()` into the scan's and the cross-file's `new` (their beads), with the same `instruments`
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov: the store's points, one variant each; `MeterPoint(` is written only in this file (types.rs)]
pub enum ryo_store::domain::tables::types::StorePoint::FactoryWorker  [new: PROFILING-DI 29 Nov: "store.factory.worker"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesPrepare  [new: PROFILING-DI 29 Nov: "store.tables.prepare"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesWrite  [new: PROFILING-DI 29 Nov: "store.tables.write"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesWriteRetained  [new: PROFILING-DI 29 Nov: "store.tables.write_retained"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesWriteFilled  [new: PROFILING-DI 29 Nov: "store.tables.write_filled"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesDistinct  [new: PROFILING-DI 29 Nov: "store.tables.distinct"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesRelease  [new: PROFILING-DI 29 Nov: "store.tables.release"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesPack  [new: PROFILING-DI 29 Nov: "store.tables.pack"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesRenumber  [new: PROFILING-DI 29 Nov: "store.tables.renumber"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesPopulation  [new: PROFILING-DI 29 Nov: "store.tables.population"]
pub enum ryo_store::domain::tables::types::StorePoint::TablesAnswers  [new: PROFILING-DI 29 Nov: "store.tables.answers"]
pub enum ryo_store::domain::tables::types::StorePoint::ReaderTranslate  [new: PROFILING-DI 29 Nov: "store.reader.translate"]
pub enum ryo_store::domain::tables::types::StorePoint::ReaderIndex  [new: PROFILING-DI 29 Nov: "store.reader.index"]
pub enum ryo_store::domain::tables::types::StorePoint::PopulationPostings  [new: PROFILING-DI 29 Nov: "store.population.postings"]
pub enum ryo_store::domain::tables::types::StorePoint::PopulationFull  [new: PROFILING-DI 29 Nov: "store.population.full"]
pub enum ryo_store::domain::tables::types::StorePoint::WriterColumn  [new: PROFILING-DI 29 Nov: "store.writer.column"]
pub enum ryo_store::domain::tables::types::StorePoint::WriterGather  [new: PROFILING-DI 29 Nov: "store.writer.gather"]
pub enum ryo_store::domain::tables::types::StorePoint::WriterAppend  [new: PROFILING-DI 29 Nov: "store.writer.append"]
pub enum ryo_store::domain::tables::types::StorePoint::WriterFinish  [new: PROFILING-DI 29 Nov: "store.writer.finish"]
pub enum ryo_store::domain::tables::types::StorePoint::FillTake  [new: PROFILING-DI 29 Nov: "store.fill.take"]
pub enum ryo_store::domain::tables::types::StorePoint::FillColumn  [new: PROFILING-DI 29 Nov: "store.fill.column"]
pub enum ryo_store::domain::tables::types::StorePoint::PoolTake  [new: PROFILING-DI 29 Nov: "store.pool.take"]
impl core::convert::From<ryo_store::domain::tables::types::StorePoint> for ryo_measure::instruments::types::MeterPoint  [new: PROFILING-DI 29 Nov: the one place a store point becomes its stable name]
impl core::clone::Clone for ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov: derived (Clone, Copy, Debug, PartialEq, Eq)]
impl core::marker::Copy for ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov]
impl core::fmt::Debug for ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov]
impl core::cmp::PartialEq for ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov]
impl core::cmp::Eq for ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov]
pub use ryo_store::domain::tables::types::StorePoint  [new: PROFILING-DI 29 Nov: the root re-export, so a test names the store's points]
```
A call site reads `let start = self.instruments.enter(StorePoint::TablesDistinct.into()); .. self.instruments.leave(start, MeterRowsIn(rows), MeterRowsOut(kept));`.

## Landing-gate lines
Each: "+0.2% instructions or less against build 139 on fastapi and dagster, with AllOff" (`PRICE_BY_CRATE=1`, `CRATE ryo_store`).
- `store.factory.worker` (per job per worker)
- `store.tables.prepare` (per step)
- `store.tables.write`, `store.tables.write_retained`, `store.tables.write_filled` (per table)
- `store.tables.distinct` (per set)
- `store.tables.release` (per table)
- `store.tables.pack` (per file per crossing)
- `store.tables.renumber` (per carried block)
- `store.tables.population` (per cross-file run)
- `store.tables.answers` (per rule per file)
- `store.reader.translate`, `store.reader.index` (once per column per table)
- `store.population.postings`, `store.population.full` (once per column, once per population)
- `store.writer.column`, `store.writer.gather`, `store.writer.append`, `store.writer.finish` (per set, per table)
- `store.fill.take`, `store.fill.column` (per filled column)
- `store.pool.take` (per column taken from the pool)
And peak memory at build 139 or better beyond its noise floor (G2): the kit adds a field to `Stores`, `Store`, the table inner and the writer, zero-sized under `AllOff`.

## Removed profiling code
- profiling.md:425 (section 6.2, row `outbound/store`): METERED "through `ryo_table::{Tables, StoreFactory}` (implementer `ryo_store::..` in the METER lines)". Gone under B: no `Metered<_, _>` decorator over the store, no implementer name from a wrapper; the store's own `StorePoint` names its points. The restored divan bench (`benches/performance/store/bench.rs`, moves.tsv row 58) stays and builds its `Stores` with `Kit::all_off()`.
- profiling.md:307 (M6: `ryo_measure::CountingAllocator` used by every contract test): the amended `domain/measure` holds no real tool. `tests/allocations.rs` (moves.tsv row 55: "the table fixtures' CountingAllocator") takes the one allocation counter from `tools/profile_tools` as a dev-dependency only: the pick and the conflict are bead .1's "Removed" line; until `instruments-composed-at-edge` allows a test-binary dev-dependency, the store's three NOCOPY binaries cannot count.
- CONFLICT with B rule 2 ("No feature flags in engine crates") and `no-local-timing`: the `crossings` feature (api.txt:38-40; sheet.md:501-505; brief.md:37 and :59 `cargo test -p idiomatic-sh-ryo-store --features crossings`; moves.tsv row 56 `tests/crossings.rs`; tests.tsv `crossings_on_the_real_store_match_the_fixture`) puts counters into `Store`, `WorkerReader`, `WorkerColumn` and `WorkerWriter` behind a feature. Pick: the feature goes. The test's two halves are kept: owned cells 0 is already `store_runs_the_nocopy_contract_cases` (allocations); "translated and indexed once per column" becomes `translation_and_index_enter_once_per_column`, the scripted sequence over `Stores::new(Kit::all_off().with_counts(RecordingCounts::new()))` counting enters of `store.reader.translate` and `store.reader.index`. That needs a per-point enter count on `ryo_measure::counts::fixtures::RecordingCounts` (its listing has only `points`, each point once): domain/measure's bead.
- brief.md:49 and :67 (G4 `nm .. grep -cE 'Crossings|CountingStore|CountingAllocator'`): becomes the brief's G4, 0 real-tool symbols (the `tools/profile_tools` adapters) in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`, plus 0 `Crossings|CountingStore`.

## Done when
- `cargo tree -p idiomatic-sh-ryo-store -e normal --depth 1`   lists idiomatic-sh-ryo-table, idiomatic-sh-ryo-measure and rustc-hash only (no `profile_tools`)
- `git grep -n -E 'cfg\(feature|Instant::now|cpu_time|tracing::|profile_tools|crossings' -- crates/ryo/crates/outbound/idiomatic-sh-ryo-store/src crates/ryo/crates/outbound/idiomatic-sh-ryo-store/Cargo.toml`   prints nothing
- `git grep -n 'MeterPoint(' -- crates/ryo/crates/outbound/idiomatic-sh-ryo-store | grep -v 'src/domain/tables/types.rs'`   prints nothing
- `cargo public-api -p idiomatic-sh-ryo-store -sss > /tmp/ryo_store.api && python3 /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/checks/listing-diff.py ryo_store /tmp/ryo_store.api`   prints nothing, with the lines of "Constructors after" and "Points" on api.txt
- `cargo nextest run -p idiomatic-sh-ryo-store`   passes, with the new row `store_enters_every_point` (a scripted sequence touching every `Tables`, `TableWrite`, `TableFill` and `StoreFactory` call, a lent column, a first `matching` and a population probe, over `Stores::new(Kit::all_off().with_counts(RecordingCounts::new()))`: `points()` holds all 22 `StorePoint` names) and `translation_and_index_enter_once_per_column`; no test needs a feature
- `for p in fastapi dagster; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py $GATE_TAG || echo "BREACH $p"; done`   prints no BREACH line and each `CRATE ryo_store` line is within +0.2% (images built with `Kit::all_off()`)
- `(cd crates/ryo && tm check)` with the tree-built tm: no finding under `crates/outbound/idiomatic-sh-ryo-store` from the rules that hold this crate: `service-takes-instruments` (its one constructor `Stores::new` takes `I: Instruments`, generic), `instruments-composed-at-edge` (no real tool named, no `profile_tools` dependency), `no-local-timing` (no clock, counter or span outside the kit, the `crossings` counters gone)
- gate G4: `for i in tm vec vec_ts vec_rust ryo; do nm --defined-only <OUTDIR>/$i | grep -cE 'profile_tools|Crossings|CountingStore'; done`   prints 0 five times

## Not checked
- Whether `service-takes-instruments` as worded (`<Concept>Service::new`) matches an adapter's factory named `Stores::new`; this file assumes the rule covers every engine constructor.
- `write_filled` is on the table listing (api.txt:71) but no store impl line for it was found in this listing; its point is listed here anyway.
- The real tool type names in `tools/profile_tools` (the measuring line names the kit's slots only).
- Whether the per-column `store.pool.take` point moves `ryo_store` instructions beyond +0.2% under `AllOff` (it should compile away; not measured).
