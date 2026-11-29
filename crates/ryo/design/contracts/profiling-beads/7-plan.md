# ryo-fmx3.1.13.23.4.166.7: domain/plan

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: When rules load, lowers each pack of the request once and splits it into one plan per rule, and decides up front what each rule's plan needs: which steps run per file, what crosses between files, and which kind words are unknown; each worker then merges the plans of its rules into one program through `logical` (summary.md).
INJECTED TODAY:
- `LowerService` takes operators' comparisons, relations' catalog and operators' catalog: `pub fn ryo_plan::lower::service::LowerService::new(E::Compare, E::Catalog, E::Operators) -> Self where E: ryo_plan::lower::service::LowerEnv` (api.txt:167; `LowerEnv::Compare: ryo_operators::Compare + Send + Sync`, `LowerEnv::Catalog: ryo_relations::Catalog + Send + Sync`, `LowerEnv::Operators: ryo_operators::OperatorCatalog + Send + Sync`, api.txt:170-172).
- Its five working concepts (`Expansion`, `Typing`, `Passes`, `KindCheck`, `Partition`) are `pub(crate)` traits built inside the service (sheet.md:547-567), so none can be swapped, and none is measured on its own.
- No profiling collaborator. Build 139's ledger never named the lowering. Its admission's cut ran inside the ledger's scope at X/check_session/replay/batch.rs:173 and :203, and was not timed apart.

## Parts (one row each; every candidate considered, including the ones that stay private)
X = `crates/ryo/crates/executor/src`, Q = `crates/ryo/crates/query_language/src`, L = `Q/domain/plan_lowering`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Lower::lower`: every pack of a request | X/lower.rs:120 (`query_batch`); per rule at X/check_session.rs:96 (`query_parts`, X/lower.rs:90) | request (load) | point | `plan.lower` | in: rules in the packs; out: planned rules | L4, L5 |
| One pack lowered alone (M9) | X/lower.rs:141 (`lowered(.., Expanded)`); L/service.rs:25 (`lowered`) | pack per load | point | `plan.lower.pack` | in: rules of the pack; out: steps | L5 |
| Expansion: numbered, hash-consed steps, arguments read | L/expansion/service.rs:33 (`expanded`) | pack per load | point | `plan.expansion` | out: steps | L5 |
| Step numbering (hash-consing one step) | L/numbering/service.rs:17 (`interned`) | element (each step) | none: per-element | - | - | L5 |
| Typing: each step's typed columns, and the refusals that need them | Q/inbound/use_cases/typecheck/use_case.rs:120 (the older lowering whose refusals move to `typing`; design-ryoql-lowering.md) | rule per load | point | `plan.typing` | in: steps typed | L2, L5 |
| The marking passes (semijoins, counts, axes with pushdown) | L/service.rs:32 (`mark_through`); L/semijoins/service.rs:15; L/counts/service.rs:11; L/axes/service.rs:14; L/pushdown.rs:17 | pack per load | inject (swappable) | trait `ryo_plan::passes::interface::Passes` (was `pub(crate)`, sheet.md:563); `PassesService::new(I)` is build 139's passes | - | L16, L29(b), L5 |
| One pass | L/semijoins/service.rs:15, L/counts/service.rs:11, L/axes/service.rs:14 | pack per load | point (in `PassesService`) | `plan.passes.semijoins`, `plan.passes.counts`, `plan.passes.axes` | out: steps marked | L16, L29(b) |
| Step uses (who reads which column) | L/readers/service.rs:21 (`step_uses`) | pack per load | point (in `PassesService`, before the passes) | `plan.passes.uses` | none (0, 0) | L5 |
| A column's use, asked per step and column | L/readers/service.rs:166 (`used`) | element (each step and column) | none: per-element | - | - | L36 |
| The cut: each rule's file and cross-file split, crossings, slice | X/finish/partition.rs:328 (`partition`), :54 (`file_steps`); called at X/check_session/replay/batch.rs:173, :203 | rule per load | inject (swappable) | trait `ryo_plan::partition::interface::Partition` (was `pub(crate)`, sheet.md:567); `PartitionService::new(I)` is build 139's cut | - | L36, L11 |
| One rule's cut | X/finish/partition.rs:328 | rule per load | point (in `PartitionService`) | `plan.partition` | in: the rule's steps; out: crossings | L36 |
| The kind check: each rule's first unknown kind word | Q/domain/kind_check/service.rs:137 (`unknown_word`), :18 (`asked`); X/check_session/kinds.rs:11; once per program at X/check_session.rs:131 | rule per load | point | `plan.kind_check` | none (0, 0) | L2 |
| One word against the vocabularies | Q/domain/kind_check/service.rs:115 (`names_kind`) | element (each kind word) | none: per-element | - | - | - |
| `Lower::logical`: a worker's rules merged into one program | X/check_session.rs:951 (`ReaderPlan::default`), :989 (`merged.finish()`); X/check_session/shared.rs:10 | worker open (M8, M9) | point | `plan.logical` | in: rules; out: nodes | L4, L7 |
| One step appended to the merged program | X/check_session/shared.rs:52 (`self.steps.append`); L/shared.rs:19 (`append`) | element (each step) | none: per-element | - | - | L4 |
| `Lower::judge`: one query's steps and headings (validate, `query run`) | Q/inbound/use_cases/typecheck/keeper.rs:30 (`lowered_plan`); Q/inbound/use_cases/typecheck/use_case.rs:143, :148 | query | point | `plan.judge` | out: steps | - |
| Operator shapes asked while typing (`OperatorCatalog::shape`) | X/finish/partition.rs:191 (`exec.schema(run, i)` in a throwaway run) | node per load | point (operators' `operators.catalog.shape`, bead .5; not this crate's) | `operators.catalog.shape` | - | L5 |

## Constructors after
```
pub struct ryo_plan::lower::service::LowerService<E>  [unchanged line: the passes, the cut and the instruments are members of the environment]
pub fn ryo_plan::lower::service::LowerService::new(E::Compare, E::Catalog, E::Operators, E::Passes, E::Partition, E::Instruments) -> Self where E: ryo_plan::lower::service::LowerEnv  [changed: PROFILING-DI 29 Nov: was `new(E::Compare, E::Catalog, E::Operators)`; the marking passes and the cut were built privately (`pub(crate)` concepts) and are injected so either can be swapped; enters `plan.lower`, `.lower.pack`, `.expansion`, `.typing`, `.kind_check`, `.logical`, `.judge`]
pub type ryo_plan::lower::service::LowerEnv::Passes: ryo_plan::Passes  [new: PROFILING-DI 29 Nov]
pub type ryo_plan::lower::service::LowerEnv::Partition: ryo_plan::Partition  [new: PROFILING-DI 29 Nov]
pub type ryo_plan::lower::service::LowerEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
pub struct ryo_plan::passes::service::PassesService<I>  [new: PROFILING-DI 29 Nov: build 139's marking passes (semijoins, counts, axes, pushdown), moved; was crate-private]
pub fn ryo_plan::passes::service::PassesService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: enters `plan.passes.uses`, `.semijoins`, `.counts`, `.axes`]
impl<I: ryo_measure::Instruments> ryo_plan::Passes for ryo_plan::passes::service::PassesService<I>  [new: PROFILING-DI 29 Nov]
pub struct ryo_plan::partition::service::PartitionService<I>  [new: PROFILING-DI 29 Nov: build 139's cut (X/finish/partition.rs), moved; was crate-private]
pub fn ryo_plan::partition::service::PartitionService::new(I) -> Self where I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: enters `plan.partition`]
impl<I: ryo_measure::Instruments> ryo_plan::Partition for ryo_plan::partition::service::PartitionService<I>  [new: PROFILING-DI 29 Nov]
```

## Traits added
```
pub trait ryo_plan::passes::interface::Passes: Send + Sync  [new: PROFILING-DI 29 Nov: was `pub(crate) trait Passes { mark }`; CROSSED: per pack per load]
pub fn ryo_plan::passes::interface::Passes::mark(&self, &mut ryo_plan::expansion::steps::value::Steps)  [new: CROSSED: per pack per load; marks the expanded steps in place, as build 139's `mark_through` does]
pub trait ryo_plan::partition::interface::Partition: Send + Sync  [new: PROFILING-DI 29 Nov: was `pub(crate) trait Partition { cut }`; CROSSED: per rule per load]
pub fn ryo_plan::partition::interface::Partition::cut(&self, &ryo_plan::expansion::steps::value::Steps, ryo_operators::RuleOrdinal) -> ryo_plan::partition::partitioned_rule::value::PartitionedRule  [new: CROSSED: per rule per load]
pub struct ryo_plan::expansion::steps::value::Steps  [new: PROFILING-DI 29 Nov: the expanded, typed steps of one pack, private fields (was crate-private); public only so the two seams can name it]
pub struct ryo_plan::partition::partitioned_rule::value::PartitionedRule  [new: PROFILING-DI 29 Nov: one rule's `RuleCut` and `RuleSlice` as the cut answers them, private fields (was crate-private)]
```

## Composition (the edge)
```rust
// product and gate images: every slot Off
let tools = ryo_measure::Kit::all_off();                                   // ryo_measure::AllOff
struct LowerParts; impl ryo_plan::lower::service::LowerEnv for LowerParts {
    type Compare = ryo_operators::CompareService<ryo_measure::AllOff>;
    type Catalog = ryo_relations::CatalogService<ryo_measure::AllOff>;
    type Operators = ryo_operators::OperatorCatalogService<ryo_measure::AllOff>;
    type Passes = ryo_plan::PassesService<ryo_measure::AllOff>;
    type Partition = ryo_plan::PartitionService<ryo_measure::AllOff>;
    type Instruments = ryo_measure::AllOff; }
let lower = ryo_plan::LowerService::<LowerParts>::new(compare.clone(), relation_catalog.clone(), operator_catalog.clone(),
    ryo_plan::PassesService::new(tools.clone()), ryo_plan::PartitionService::new(tools.clone()), tools.clone());

// *_metered images: the same line, the environment's types over the real kit:
let tools = ryo_measure::Kit::all_off()
    .with_clock(profile_tools::clock::ThreadClock::new())
    .with_allocations(profile_tools::allocations::CountedAllocations::new())
    .with_counts(profile_tools::counts::RowCounts::new());
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_plan::lower::types::PlanPoint  [new: PROFILING-DI 29 Nov: every point this crate's services enter; `Copy`]
pub enum ryo_plan::lower::types::PlanPoint::Lower  [new: "plan.lower"]
pub enum ryo_plan::lower::types::PlanPoint::LowerPack  [new: "plan.lower.pack"]
pub enum ryo_plan::lower::types::PlanPoint::Expansion  [new: "plan.expansion"]
pub enum ryo_plan::lower::types::PlanPoint::Typing  [new: "plan.typing"]
pub enum ryo_plan::lower::types::PlanPoint::PassUses  [new: "plan.passes.uses"]
pub enum ryo_plan::lower::types::PlanPoint::PassSemijoins  [new: "plan.passes.semijoins"]
pub enum ryo_plan::lower::types::PlanPoint::PassCounts  [new: "plan.passes.counts"]
pub enum ryo_plan::lower::types::PlanPoint::PassAxes  [new: "plan.passes.axes"]
pub enum ryo_plan::lower::types::PlanPoint::Partition  [new: "plan.partition"]
pub enum ryo_plan::lower::types::PlanPoint::KindCheck  [new: "plan.kind_check"]
pub enum ryo_plan::lower::types::PlanPoint::Logical  [new: "plan.logical"]
pub enum ryo_plan::lower::types::PlanPoint::Judge  [new: "plan.judge"]
impl ryo_measure::Point for ryo_plan::lower::types::PlanPoint  [new: the stable names above]
```

## Landing-gate lines
None: no new seam or point is crossed per step. `Passes::mark` and the pass points are crossed per pack per load, `Partition::cut`, `plan.partition`, `plan.typing` and `plan.kind_check` per rule per load, `plan.logical` per worker open, `plan.judge` per query. Start-up is guarded instead: `startup_wall` and `startup_cpu` hold at build 139 or better beyond the noise floor (Python start-up nf139 297.8-299.1 ms), with AllOff. `plan.logical` runs on every worker's open, so `prep` (CHECK_SESSION) also holds beyond its noise floor.

## Removed profiling code
None in this crate's pages: summary.md, sheet.md, api.txt, brief.md, moves.tsv and tests.tsv name no `Profile`, ledger, metered attribute, `Timed` wrapper or Env profile slot. `edges/measure/api.txt` (design A) lists `impl Lower for Timed<Inner>`. It goes with that listing.

## Done when
- api.txt carries every line under "Constructors after", "Traits added" and "Points", tagged `[changed|new: PROFILING-DI 29 Nov ..]`, and the listing check passes. sheet.md's tree (sheet.md:563, :567) shows `passes/` and `partition/` as public concepts with their services.
- `LowerService` builds no `PassesService` and no `PartitionService` itself, and check-di.py passes with no exemption.
- Tastemaker holds this crate with: `service-takes-instruments` (LowerService, PassesService and PartitionService each take an `ryo_measure::Instruments` value in `new`), `instruments-composed-at-edge` (no real tool type and no `profile_tools` dependency in this crate), and `no-local-timing` (no clock, allocator counter, span or profiler call in this crate). Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`.
- Contract tests (tests.tsv rows): with ryo_measure's recording fixture, `lower` over a two-pack request enters `plan.lower` once, `plan.lower.pack` twice, and `plan.partition` and `plan.kind_check` once per rule, with every enter left. A `Passes` that marks nothing gives a plan whose findings equal the standard plan's on the fixture packs (the passes are optimisations). A fixture `Partition` answering `FileLocal` for every rule is accepted by `lower`, and the plan carries it.
- On a `vec_metered` start-up run (zero files), METER lines name `plan.lower`, `plan.expansion`, `plan.typing`, `plan.passes.*`, `plan.partition` and `plan.kind_check`, so L5 (faster lowering: 412 rules in 95-98 ms) is split by phase.
- `ryo_plan` instructions within +0.2% of build 139's mapped functions on fastapi and dagster (`price-root-split.py`, `PRICE_BY_CRATE=1`, AllOff images).

## Not checked
- `Instruments`, `Point`, `Kit`, `AllOff`, the rows arguments and the profile_tools adapter names are assumed from BRIEF.md's AMENDMENT. Their exact paths belong to the measure bead. `CompareService<AllOff>`, `CatalogService<AllOff>` and `OperatorCatalogService<AllOff>` assume beads .5 and relations' bead.
- The plan sheet puts only "pushdown and axis marks" in `Passes` (sheet.md:563). Build 139's `mark_through` also runs semijoins and counts (L/service.rs:32-45). I put all four in `Passes`. If semijoins and counts belong to expansion, their points move with them.
- `Partition::cut` takes only the steps and the rule. That assumes `Steps` carries each step's typed columns (from `Typing`), so the cut needs no catalog, where build 139 asked a throwaway run for shapes (X/finish/partition.rs:191). Not proved by a stub.
- Making `Steps` and `PartitionedRule` public, with private fields, only to let the seams name them is a listing change the sheet's author must accept. The alternative is keeping both concepts crate-private and swappable only by an in-crate edit. That leaves L16 and L36 without a seam the edge can swap.
- `Expansion`, `Typing` and `KindCheck` stay crate-private (points only). No lever in levers.md names one of them alone (L5 is "lowering's own passes").
