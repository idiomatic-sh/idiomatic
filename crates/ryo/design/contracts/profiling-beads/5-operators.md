# ryo-fmx3.1.13.23.4.166.5: domain/operators

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Says what every query operator means (its name, arguments, output columns and the code that computes it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when asked (summary.md).
INJECTED TODAY: nothing. Every service is a unit service built with no collaborator:
- `pub fn ryo_operators::prepare::service::PrepareService::new() -> Self` (api.txt:427)
- `pub fn ryo_operators::run::service::RunService::new() -> Self` (api.txt:431; main's `new(matching: Arc<dyn MatchingPort>)` lost its port)
- `pub fn ryo_operators::operator_catalog::service::OperatorCatalogService::new() -> Self` (api.txt:435)
- `pub fn ryo_operators::compare::service::CompareService::new() -> Self` (api.txt:439)
- `ProfileService::new()` (api.txt:495) is already under NO LONGER PUBLIC (PROFILING 29 Nov, O2). The 34 kernels and the 14 functions are private collections (api.txt:443-456), so none of them can be swapped, and none is measured on its own.

## Parts (one row each; every candidate considered, including the ones that stay private)
X = `crates/ryo/crates/executor/src`. Build 139's ledger sites in this crate's code are X/finish.rs:1686 (`res`), :1786 (`probe`), :1877 (`eval`) and :3479 (`rows_in`). They are the starting list for the points.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| The 34 kernels, one item per operator: build 139's text switch `Exec::step`, plus union, antijoin and select dispatched before it | X/finish.rs:2041 (arms :2047-:2426), :1981, :1982, :1996 (X/finish/empty_sel.rs:174) | step (one kernel run per node per file) | inject (swappable) | trait `ryo_operators::kernels::interface::Kernels` (new); collection item = one `OperatorsItem` per `OperatorCall` variant; `KernelsService::new(I)` is the standard 34, and `.with(OperatorName::Select, other)` swaps one | - | L12, L13, L14, L17, L29(c), L30, L45 |
| One kernel run (around `Kernels::kernel` in the run driver) | X/finish.rs:1686 (`res`, ledger `enter`), X/finish.rs:2041 | step | point | `operators.kernel.<word>` (`OperatorsPoint::Kernel(OperatorName)`; `<word>` is `OperatorCatalog::word`, e.g. `operators.kernel.group-count`) | in: rows of the inputs the kernel read (each input's count, read once per input per run); out: the node's rows | L12, L13, L14, L23, L29(c), L45 |
| A node asked of `run` (pull, memo, gate, kernel; inclusive) | X/finish.rs:1876 (`eval`; ledger `enter` :1877) | emitted node per file | point | `operators.run` | out: the node's rows | L15, L23, L45 |
| The input gate: the gate input made first and a step over an empty gate input answered before any set-up | X/finish.rs:1739, :1743 | step | point (counted inside `operators.run`; the gate input's own make is its `operators.kernel.<word>`) | `operators.run` | as `operators.run` | L23 |
| The file-decided early stop (`empty_when`: kinds absent, path test fails, no-row and literal leaves) | X/finish/known.rs:70 (`known_empty`, called at X/finish.rs:1735 behind `VEC_NO_KNOWN`); X/finish/emptyprop.rs:51 | node per file | inject (swappable) | trait `ryo_operators::stops::interface::Stops` (new); `StopsService::new(I)` is build 139's check. A stops value that always answers `Go` reproduces sheet 7a's ablation by swap, not by an environment switch | - | L23 |
| One early-stop check | X/finish/known.rs:70 | node per file | point | `operators.stop` (`OperatorsPoint::Stop`) | none (0, 0); stops fired = `operators.run` calls less `operators.kernel.*` calls | L23 |
| Fill on first read (`PlanInputs::fill`, called by `run`) | X/finish.rs:2438 (`load_fact`), X/finish.rs:2468 (`base`) | relation per file | point | `operators.fill` | out: the filled relation's rows | L19, L20, L27 |
| Keyed antijoin probe of the right side by the left's distinct keys (M7) | X/finish.rs:1785 (`probe`; ledger `enter` with `keys.len()` at :1786) | antijoin kernel run | point (in `KernelsService`) | `operators.kernel.antijoin.probe` | in: distinct keys; out: rows probed | L13 |
| Semijoin band scan of a select with a probed side | X/finish/band.rs:103 (`band_rows`) | select kernel run | point (in `KernelsService`) | `operators.kernel.select.band` | in: kept-side rows; out: kept rows | L12, L14 |
| Closure and follow adjacency, made once per file | X/finish.rs:1957 (`Exec::lazy`) | closure node per file | point (in `KernelsService`) | `operators.kernel.closure.adjacency` | in: edge rows | L14 |
| Render batch (`Resources::render`, one call per set) | X/finish.rs:2359 (build 139 calls `p.render` once per row; the draft batches per set, api.txt:411) | kernel run (render-syntax) | point (in `KernelsService`) | `operators.render` | in: requests; out: outcomes | L27 |
| One `prepare` call (a worker's program) | X/finish.rs:1279 (`Exec::new`), X/finish/plan_load.rs:51 (`from_typed`) | worker open (M8) | point | `operators.prepare` | in: logical nodes; out: prepared nodes | L7 |
| One operator's prepare (select, union and antijoin preps, schemas) | X/finish/select_kernel.rs:341 (`ksel_prep`), X/finish/union_kernel.rs:51, X/finish/antijoin_kernel.rs:40, X/finish.rs:1348 (`schema`), X/finish.rs:1587 (`sel`) | node per prepare | point (in `PrepareService`, around `Kernels::prepare`) | `operators.prepare.<word>` | none (0, 0) | L7, L12 |
| Function and pattern binding at prepare (regex compile, glob compile, word sets) | X/finish.rs:386 (`Run::re`), X/finish/symbol_predicate.rs:154 (`PreparedGlob::new`) | distinct comparison per prepare | inject (swappable): `Compare` (existing trait, api.txt:48) handed to `PrepareService::new`; today built nowhere | `ryo_operators::compare::interface::Compare` | - | L17, L29(c) |
| One bound comparison | X/finish.rs:386 | distinct comparison per prepare, and per plan kind check | point (in `CompareService::bind`) | `operators.compare.bind.<function>` (`OperatorsPoint::Bind(Function)`) | none (0, 0) | L17, L29(c) |
| Output shape of a call (`OperatorCatalog::shape`, plan's typing) | X/finish.rs:1348 (`schema`, asked through a throwaway run) | node per load | point (in `OperatorCatalogService::shape`) | `operators.catalog.shape` | none (0, 0) | L5 |
| Operator word lookup (`find`, `word`) | crates/ryo/crates/query_language/src/domain/syntax/constants.rs:66 (`operator_named`) | token (each operator word the parser reads) | none: per-token | - | - | L6 |
| Expression evaluation | X/finish.rs:4106 (`eval`) | row | none: per-row | - | - | L16 |
| Function call (14 functions) | X/finish.rs:4180 (`call`) | row | none: per-row | - | - | L17 |
| A bound test's answer, cached per interned word | X/finish/symbol_predicate.rs:43 (`Bound::answer`) | element (per `TextId`) | none: per-element | - | - | L17 |
| Select row filter | X/finish/select_kernel.rs:157 (`filter`) | row | none: per-row | - | - | L12 |
| Antijoin knock-out | X/finish/antijoin_kernel.rs:151 (`knock`) | row | none: per-row | - | - | L13 |
| Interning a word inside a kernel | X/finish.rs:360 (`Run::sym`) | token | none: per-token | - | - | L8 |
| Rows read into a view (the ledger's `rows_in`) | X/finish.rs:3479 | step | point (folded into the rows-in of `operators.kernel.select`) | `operators.kernel.select` | in | L12 |
| Keyed join and keyed sub-select reads | X/finish/select_kernel.rs:524 (`VEC_NO_KEYED_JOIN`) | step | point (inside `operators.kernel.select`; no point of their own: sheet 7a drops them as a loss) | `operators.kernel.select` | as the kernel | L14 |

## Constructors after
```
pub struct ryo_operators::prepare::service::PrepareService<K, C, I>  [changed: PROFILING-DI 29 Nov: holds the kernels it prepares each node with, the comparisons it binds tests with, and the instruments; was a unit struct]
pub fn ryo_operators::prepare::service::PrepareService::new(K, C, I) -> Self where K: ryo_operators::Kernels, C: ryo_operators::Compare, I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new() -> Self`; the per-operator prepare and the test binding are injected so they can be swapped; the instruments are called at `operators.prepare` and `operators.prepare.<word>`]
impl<K: ryo_operators::Kernels, C: ryo_operators::Compare, I: ryo_measure::Instruments> ryo_operators::Prepare for ryo_operators::prepare::service::PrepareService<K, C, I>  [changed: PROFILING-DI 29 Nov: was `impl Prepare for PrepareService`]
pub struct ryo_operators::run::service::RunService<K, T, I>  [changed: PROFILING-DI 29 Nov: holds the kernels, the early stops and the instruments; was a unit struct]
pub fn ryo_operators::run::service::RunService::new(K, T, I) -> Self where K: ryo_operators::Kernels, T: ryo_operators::Stops, I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new() -> Self`; the 34 kernels (was a private collection) and the file-decided stop (was `known_empty` behind `VEC_NO_KNOWN`) are injected; the instruments are called at `operators.run`, `operators.kernel.<word>`, `operators.fill`]
impl<S: ryo_table::Tables, K: ryo_operators::Kernels, T: ryo_operators::Stops, I: ryo_measure::Instruments> ryo_operators::Run<S> for ryo_operators::run::service::RunService<K, T, I>  [changed: PROFILING-DI 29 Nov: was `impl<S: Tables> Run<S> for RunService`]
pub struct ryo_operators::compare::service::CompareService<I>  [changed: PROFILING-DI 29 Nov: holds the instruments]
pub fn ryo_operators::compare::service::CompareService::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new() -> Self`; called at `operators.compare.bind.<function>`]
impl<I: ryo_measure::Instruments> ryo_operators::Compare for ryo_operators::compare::service::CompareService<I>  [changed: PROFILING-DI 29 Nov]
pub struct ryo_operators::operator_catalog::service::OperatorCatalogService<I>  [changed: PROFILING-DI 29 Nov: holds the instruments]
pub fn ryo_operators::operator_catalog::service::OperatorCatalogService::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: was `new() -> Self`; called at `operators.catalog.shape` only (`find`, `word` are per token)]
impl<I: ryo_measure::Instruments> ryo_operators::OperatorCatalog for ryo_operators::operator_catalog::service::OperatorCatalogService<I>  [changed: PROFILING-DI 29 Nov]
pub struct ryo_operators::kernels::service::KernelsService<I>  [new: PROFILING-DI 29 Nov: the standard 34 kernels (the one generated `match` over `OperatorCall`, replacing `Exec::step`); holds the instruments for the in-kernel points]
pub fn ryo_operators::kernels::service::KernelsService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: the standard set; called at `operators.kernel.antijoin.probe`, `operators.kernel.select.band`, `operators.kernel.closure.adjacency`, `operators.render`]
pub fn ryo_operators::kernels::service::KernelsService::with<X: ryo_operators::Kernels>(self, ryo_operators::OperatorName, X) -> ryo_operators::kernels::swapped::value::Swapped<Self, X>  [new: PROFILING-DI 29 Nov: swaps one operator's kernel and prepare for X's; every other operator stays the standard one]
impl<I: ryo_measure::Instruments> ryo_operators::Kernels for ryo_operators::kernels::service::KernelsService<I>  [new: PROFILING-DI 29 Nov]
pub struct ryo_operators::kernels::swapped::value::Swapped<K, X>  [new: PROFILING-DI 29 Nov: a kernel set with one operator answered by X (private fields: base, name, item)]
pub fn ryo_operators::kernels::swapped::value::Swapped::with<Y: ryo_operators::Kernels>(self, ryo_operators::OperatorName, Y) -> ryo_operators::kernels::swapped::value::Swapped<Self, Y>  [new: PROFILING-DI 29 Nov: swaps another]
impl<K: ryo_operators::Kernels, X: ryo_operators::Kernels> ryo_operators::Kernels for ryo_operators::kernels::swapped::value::Swapped<K, X>  [new: PROFILING-DI 29 Nov]
pub struct ryo_operators::stops::service::StopsService<I>  [new: PROFILING-DI 29 Nov: build 139's file-decided stop over `PreparedProgram::empty_when` (known.rs, emptyprop.rs, filter_order.rs), moved]
pub fn ryo_operators::stops::service::StopsService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: called at `operators.stop`]
impl<I: ryo_measure::Instruments> ryo_operators::Stops for ryo_operators::stops::service::StopsService<I>  [new: PROFILING-DI 29 Nov]
```
Each of these structs derives `Clone` (the edge hands one kernel set to both `PrepareService` and `RunService`).

## Traits added
```
pub trait ryo_operators::kernels::interface::Kernels: Clone + Send + Sync  [new: PROFILING-DI 29 Nov: one item per operator; CROSSED: per node per prepare, per step]
pub fn ryo_operators::kernels::interface::Kernels::prepare<C: ryo_operators::Compare>(&self, &ryo_operators::OperatorCall, &[&ryo_table::Shape], &C, &mut impl ryo_symbols::Intern) -> Result<ryo_operators::kernels::prepared_step::value::PreparedStep, ryo_operators::OperatorFault>  [new: CROSSED: per node per prepare (once per worker at execute's open, M8)]
pub fn ryo_operators::kernels::interface::Kernels::kernel<D: ryo_operators::Run<S>, S: ryo_table::Tables, P: ryo_operators::PlanInputs<S>, R: ryo_operators::Resources>(&self, &ryo_operators::kernels::prepared_step::value::PreparedStep, &mut ryo_operators::kernels::kernel_run::value::KernelRun<'_, D, S, P, R>) -> Result<(), ryo_operators::OperatorFault>  [new: CROSSED: per step; a kernel pulls a producer through `D` (the run driver's `Run::run`) as build 139's kernels call `self.eval` (M7); never per row]
pub struct ryo_operators::kernels::prepared_step::value::PreparedStep  [new: one node's prepared kernel state (build 139's select, union and antijoin preps), private fields; `PreparedProgram` holds one per node]
pub struct ryo_operators::kernels::kernel_run::value::KernelRun<'r, D, S, P, R>  [new: one kernel run's handles (the program, the node, the buffers, the inputs, the resources, the driver), private fields; was the crate-private `KernelRun` of api.txt:448]
pub trait ryo_operators::stops::interface::Stops: Send + Sync  [new: PROFILING-DI 29 Nov: CROSSED: per node per file]
pub fn ryo_operators::stops::interface::Stops::stopped<S: ryo_table::Tables, P: ryo_operators::PlanInputs<S>>(&self, &ryo_operators::PreparedProgram, ryo_operators::PlanNodeId, &mut ryo_operators::FileBuffers<S>, &P) -> ryo_operators::stops::types::StopAnswer  [new: CROSSED: per node per file, before the gate and before any producer or fill (sheet 7a row 7)]
pub enum ryo_operators::stops::types::StopAnswer  [new]
pub enum ryo_operators::stops::types::StopAnswer::Go  [new: the node is made]
pub enum ryo_operators::stops::types::StopAnswer::Empty  [new: the open file alone empties the node; `run` answers `NodeRows::Empty`, no producer made, no relation filled]
```

## Composition (the edge)
```rust
// product and gate images (sdk, cli): every slot Off; the services compile to build 139's code
let tools = ryo_measure::Kit::all_off();                                   // ryo_measure::AllOff
let kernels = ryo_operators::KernelsService::new(tools.clone());
let compare = ryo_operators::CompareService::new(tools.clone());
let prepare = ryo_operators::PrepareService::new(kernels.clone(), compare.clone(), tools.clone());
let run = ryo_operators::RunService::new(kernels, ryo_operators::StopsService::new(tools.clone()), tools.clone());
let catalog = ryo_operators::OperatorCatalogService::new(tools.clone());

// *_metered images: the same lines over the real kit (tools/profile_tools adapters; slot names per the measure bead)
let tools = ryo_measure::Kit::all_off()
    .with_clock(profile_tools::clock::ThreadClock::new())
    .with_allocations(profile_tools::allocations::CountedAllocations::new())
    .with_counts(profile_tools::counts::RowCounts::new());
// then the five lines above, unchanged

// a swap (an experiment build): one kernel replaced, the rest standard
let kernels = ryo_operators::KernelsService::new(tools.clone()).with(ryo_operators::OperatorName::Select, other_select);
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_operators::run::types::OperatorsPoint  [new: PROFILING-DI 29 Nov: every point this crate's services enter; `Copy`]
pub enum ryo_operators::run::types::OperatorsPoint::Prepare  [new: "operators.prepare"]
pub enum ryo_operators::run::types::OperatorsPoint::PrepareStep(ryo_operators::OperatorName)  [new: "operators.prepare.<word>"]
pub enum ryo_operators::run::types::OperatorsPoint::Bind(ryo_operators::Function)  [new: "operators.compare.bind.<function>"]
pub enum ryo_operators::run::types::OperatorsPoint::Shape  [new: "operators.catalog.shape"]
pub enum ryo_operators::run::types::OperatorsPoint::Run  [new: "operators.run"]
pub enum ryo_operators::run::types::OperatorsPoint::Stop  [new: "operators.stop"]
pub enum ryo_operators::run::types::OperatorsPoint::Fill  [new: "operators.fill"]
pub enum ryo_operators::run::types::OperatorsPoint::Kernel(ryo_operators::OperatorName)  [new: "operators.kernel.<word>"]
pub enum ryo_operators::run::types::OperatorsPoint::Probe  [new: "operators.kernel.antijoin.probe"]
pub enum ryo_operators::run::types::OperatorsPoint::Band  [new: "operators.kernel.select.band"]
pub enum ryo_operators::run::types::OperatorsPoint::Adjacency  [new: "operators.kernel.closure.adjacency"]
pub enum ryo_operators::run::types::OperatorsPoint::Render  [new: "operators.render"]
impl ryo_measure::Point for ryo_operators::run::types::OperatorsPoint  [new: the stable name above; `<word>` from the operators collection's `NAME` word, `<function>` from the functions collection's]
```

## Landing-gate lines
- `operators.kernel.<word>` and the `Kernels::kernel` call that replaces `Exec::step` (per step): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.run` (per emitted node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `Stops::stopped` and `operators.stop` (per node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.fill` (per relation per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.kernel.antijoin.probe` (per antijoin run): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.kernel.select.band` (per select run with a probed side): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.kernel.closure.adjacency` (per closure node per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `operators.render` (per render-syntax run): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.

## Removed profiling code
- api.txt:468-498: `Profile` (7 methods), the ledger types, `ProfileError`, `ProfileService` (+ `new`, impls). These are already under NO LONGER PUBLIC and must not come back.
- api.txt:459-462 (FACTORIES comment): `take_counters` "exported only under the non-default `profile` cargo feature", and the per-node `NodeCounters`, `NodeWork`, `CountedNode`, `Makings`, `NodeFed` kept for that feature. They go: per-operator CPU, calls and rows are `operators.kernel.<word>`.
- moves.tsv:3: the Cargo feature `profile`. Only `fixtures` stays.
- moves.tsv:234, :285, :312 ("exported only under the profile feature"): the counters stay crate-internal or go. No feature exports them.
- moves.tsv:588: `step_clock` "only under the profile feature" (X/finish.rs:36-41, `VEC_STEP_TIME`). It is left behind, and its clock is the kit's Clock slot.
- moves.tsv:712: empty_why "the profile feature's counters replace it". Change to: `operators.stop` and `operators.run` counts replace it.
- summary.md:3 (DATAFLOW note on `Profile` callers), :52-58 (`Profile` in USE CASES, `ProfileService::new()`), :98 (`ProfileService` in FACTORIES), :158-159 (decision 9), :165 ("execute, project, programs and lint are handed `ProfileService`").
- sheet.md:21 (the ledger in Owns), :627-629 (`profile.rs`, `profile/interface.rs` in the tree), :717 (5T2 `Profile` on `ProfileService`), :827 row 42 ("counters only under the `profile` feature"; replace with "points through the injected kit, AllOff in product"), :897 section 8 row (per-operator split under the `profile` feature; replace with `operators.kernel.<word>` METER lines), :987-989 (decision 9's ledger), :1039-1040 (Not checked: the `profile` feature).
- brief.md:2 (pick 7, `Profile::open/flush`), :25-26 and :31 (`values/src/profile.rs -> profile/...`), :52 (`profile/` in the tree), :56 (feature `profile`, NodeCounters, take_counters), :66 ("step clock only under `profile`"), :107 (the ledger exception to "no clock in a product build").
- Build 139 code this crate's work order must not carry: X/finish.rs:15 (`pub use ryo_values::profile as operators`), :36 (`step_clock`), :1767 (`timed_body`), the `self.timing` and `self.inner` clock sums (:1753, :1894-:1910), X/finish/leaf_scan.rs:20 (`table_clock`), X/finish/emptyprop.rs laps (`step_clock` at :227, :238), and the four ledger sites :1686, :1786, :1877, :3479.

## Done when
- api.txt carries every line under "Constructors after", "Traits added" and "Points", each tagged `[changed|new: PROFILING-DI 29 Nov ..]`, and none of the removed items. The listing check passes.
- `rg -n 'profile|step_clock|thread_cpu|Instant|cpu_time' crates/ryo/crates/domain/idiomatic-sh-ryo-operators/src` finds nothing. Cargo.toml has no `profile` feature and no `profile_tools` dependency.
- Tastemaker holds this crate with: `service-takes-instruments` (PrepareService, RunService, CompareService, OperatorCatalogService, KernelsService and StopsService each take `I: ryo_measure::Instruments` in `new`), `instruments-composed-at-edge` (no real tool type and no `profile_tools` in this crate), and `no-local-timing` (no clock, allocator counter, span or profiler call in this crate). Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`.
- check-di.py passes with no exemption: no service builds its kernels, stops, comparisons or instruments itself.
- Contract tests (tests.tsv rows): with ryo_measure's recording fixture, one `run` over a two-node fixture program enters `operators.run`, `operators.stop` and `operators.kernel.<word>` once per node, every enter is left, and the kernel's rows in and out equal the fixture's counts. A `Swapped` set answers the swapped operator through X and every other operator through the standard set. A `Stops` answering `Go` gives the same findings as `StopsService` (sheet 7a's ablation, by swap).
- On a `vec_metered` fastapi run, the METER lines name `operators.kernel.select`, `operators.kernel.antijoin`, `operators.kernel.union` with calls and rows, and their CPU split matches build 139's STEP-COSTS order (select, antijoin, union).
- Every landing-gate line above holds (`price-root-split.py` with `PRICE_BY_CRATE=1` on fastapi and dagster, AllOff images).

## Not checked
- The `Instruments` trait, `Point`, `Kit`, `AllOff`, the rows types and the profile_tools adapter names in Composition are assumed from BRIEF.md's AMENDMENT. Their exact paths belong to the measure bead.
- `Kernels::kernel` pulls producers through `D: Run<S>` (the driver's own public call). That keeps M7 (pulls inside a kernel), but no stub compile has proved the recursion, nor that `KernelRun` can lend `&mut FileBuffers<S>` to `D::run` and get it back inside one kernel run.
- A swapped kernel that needs a different prepared form than the standard item's `PreparedStep` must live in this crate (PreparedStep's constructors are crate-private). An item outside the crate can only delegate.
- `PrepareService` and `RunService` must be built over the same kernel set (one `PreparedStep` per node is read by the kernel that made it). Nothing in the types forces it; a contract test should.
- Whether reading each input's row count for `operators.kernel.<word>`'s rows in compiles away under AllOff is not measured. The landing-gate line decides it. If it does not compile away, rows in moves to `operators.run`.
- `RunCounts` (api.txt:107, always counted, feeds execute's `ScanCounters` and `ryo::node_counters`) is kept as a run counter of build 139 (P32/P33), not treated as profiling code. The owner may want it read from the kit's Counts slot instead.
- `OperatorsPoint` sits in `run/types.rs` because the crate has no root `types.rs`. Prepare's, compare's and the catalog's points live there too.
