# ryo-fmx3.1.13.23.4.166.8: domain/programs

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Takes a lint call's rules as text and lowers them once per call (`load`), as build 139 admits them; then, once per worker and language, binds the rules that worker needs and merges them into the worker's own plan (`bind`), as build 139's visit does before its first file (summary.md).
INJECTED TODAY:
- `LoadService` takes ryoql's parse and plan's lowering: `pub fn ryo_programs::load::service::LoadService::new(E::Parse, E::Lower) -> Self where E: ryo_programs::load::service::LoadEnv` (api.txt:140; `LoadEnv::Parse: ryo_ryoql::Parse`, `LoadEnv::Lower: ryo_plan::Lower`, api.txt:151-152).
- `BindService` takes plan's lowering and operators' prepare: `pub fn ryo_programs::bind::service::BindService::new(E::Lower, E::Prepare) -> Self where E: ryo_programs::bind::service::BindEnv` (api.txt:144; `BindEnv::Lower: ryo_plan::Lower`, `BindEnv::Prepare: ryo_operators::Prepare + Send`, api.txt:148-149).
- `LoadEnv::Profile: ryo_operators::Profile + Send + Sync` (api.txt:163) is already under NO LONGER PUBLIC (PROFILING 29 Nov, O2). It carried build 139's one ledger site in this concept: `crate::finish::operators::query(rule, &query.text)` at X/check_session/replay/batch.rs:236.

## Parts (one row each; every candidate considered, including the ones that stay private)
X = `crates/ryo/crates/executor/src`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `Load::load`: a call's rules, lowered once | X/check_session/replay/batch.rs:220 (`prepare_rules`); X/check_session.rs:313 (`prepare_many`) | call | point | `programs.load` | in: rule sources; out: accepted rules (refused ones are the difference) | L1, L2, L3, L4, L44 |
| Parse inside load (`Parse::modules` per catalog, `Parse::rules` per pack) | X/check_session.rs:330 (`parse_modules` once per catalog); X/lower.rs:26 (`parsed`) | catalog, pack per call | point (around the injected `Parse`; ryoql's own points nest inside) | `programs.load.parse` | in: rule texts; out: rule programs | L3, L6 |
| Lower inside load (`Lower::lower` over every pack) | X/lower.rs:120 (`query_batch`), X/check_session.rs:96 (per rule `query_parts`) | call | point (around the injected `Lower`; plan's points nest inside) | `programs.load.lower` | in: packs; out: planned rules | L4, L5 |
| Admission's throwaway typing and cut per program | X/check_session/replay/batch.rs:149 (`Admission::prepare`), :173, :203 | rule per call | point (moved into plan's `lower`: `plan.typing`, `plan.partition`, bead .7) | `plan.typing`, `plan.partition` | - | L2 |
| Assembling `Programs` (accepted, refused, emits, demands) | X/check_session.rs:102 (`assemble`), X/check_session.rs:88 (`Program::prepare`) | call | point | `programs.load.assemble` | in: planned rules; out: accepted rules | L2 |
| Each rule's text recorded in the step ledger | X/check_session/replay/batch.rs:236 (`operators::query`) | rule per call | none: dropped with the ledger (dormant since d93a15aab4). No point replaces it, because no point is per rule text in this crate | - | - | - |
| The parser and the lowering, swappable | X/lower.rs:27 (`winnow()` built in place), X/lower.rs:141 (`lowered` called as a free function) | call | inject (swappable): already injected (`LoadEnv::Parse`, `LoadEnv::Lower`) | `ryo_ryoql::Parse`, `ryo_plan::Lower` (existing) | - | L3, L4, L5, L6 |
| `Bind::bind`: a worker's needed rules bound and merged | X/check_session.rs:951-:989 (per visit, `merged` to `merged.finish()`); called per worker at X/check_session/worker.rs:193 | worker and language (M8) | point | `programs.bind` | in: rules needed; out: nodes in the worker's program | L7, L44 |
| One rule bound against the worker's reader and dictionary | X/check_session.rs:979 (`bind(..)` per program), X/check_session.rs:601 (`bind`) | rule per worker | point | `programs.bind.rule` | none (0, 0) | L7 |
| A literal alternative interned while binding | X/check_session.rs:668 (`run.sym(w)`) | token | none: per-token | - | - | L8 |
| The merge (`Lower::logical`) and the prepare (`Prepare::prepare`) inside bind | X/check_session.rs:989 (`merged.finish()`); X/finish/plan_load.rs:51 (`from_typed`) | worker and language | point (the injected collaborators' own points: `plan.logical`, bead .7; `operators.prepare`, bead .5) | `plan.logical`, `operators.prepare` | - | L4, L7 |
| The lowering and the prepare, swappable at bind | X/check_session.rs:951 (`shared::ReaderPlan::default()` built in place) | worker and language | inject (swappable): already injected (`BindEnv::Lower`, `BindEnv::Prepare`) | `ryo_plan::Lower`, `ryo_operators::Prepare` (existing) | - | L4, L7 |

## Constructors after
```
pub struct ryo_programs::load::service::LoadService<E>  [unchanged line: the instruments are one more member of the environment]
pub fn ryo_programs::load::service::LoadService::new(E::Parse, E::Lower, E::Instruments) -> Self where E: ryo_programs::load::service::LoadEnv  [changed: PROFILING-DI 29 Nov: was `new(E::Parse, E::Lower)` (and, before PROFILING 29 Nov O2, `new(E::Parse, E::Lower, E::Profile)`); enters `programs.load`, `.load.parse`, `.load.lower`, `.load.assemble`]
pub type ryo_programs::load::service::LoadEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: in place of the dropped `LoadEnv::Profile`]
pub struct ryo_programs::bind::service::BindService<E>  [unchanged line]
pub fn ryo_programs::bind::service::BindService::new(E::Lower, E::Prepare, E::Instruments) -> Self where E: ryo_programs::bind::service::BindEnv  [changed: PROFILING-DI 29 Nov: was `new(E::Lower, E::Prepare)`; enters `programs.bind`, `programs.bind.rule`]
pub type ryo_programs::bind::service::BindEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
```

## Traits added
None. The swappable parts (`Parse`, `Lower`, `Prepare`) are other crates' traits and are already injected.

## Composition (the edge)
```rust
// product and gate images: every slot Off
let tools = ryo_measure::Kit::all_off();                                   // ryo_measure::AllOff
struct LoadParts; impl ryo_programs::load::service::LoadEnv for LoadParts {
    type Parse = ryo_ryoql::ParseService<ryo_ryoql::SyntaxService<SyntaxParts>, ryo_measure::AllOff>;
    type Lower = ryo_plan::LowerService<LowerParts>;
    type Instruments = ryo_measure::AllOff; }
struct BindParts; impl ryo_programs::bind::service::BindEnv for BindParts {
    type Lower = ryo_plan::LowerService<LowerParts>;
    type Prepare = ryo_operators::PrepareService<KernelsOf, CompareOf, ryo_measure::AllOff>;
    type Instruments = ryo_measure::AllOff; }
let load = ryo_programs::LoadService::<LoadParts>::new(parse.clone(), lower.clone(), tools.clone());
let bind = ryo_programs::BindService::<BindParts>::new(lower, prepare, tools.clone());   // held by execute's ScanEnv

// *_metered images: the same lines, the environments' types over the real kit:
let tools = ryo_measure::Kit::all_off()
    .with_clock(profile_tools::clock::ThreadClock::new())
    .with_allocations(profile_tools::allocations::CountedAllocations::new())
    .with_counts(profile_tools::counts::RowCounts::new());
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_programs::load::types::ProgramsPoint  [new: PROFILING-DI 29 Nov: every point this crate's services enter; `Copy`]
pub enum ryo_programs::load::types::ProgramsPoint::Load  [new: "programs.load"]
pub enum ryo_programs::load::types::ProgramsPoint::LoadParse  [new: "programs.load.parse"]
pub enum ryo_programs::load::types::ProgramsPoint::LoadLower  [new: "programs.load.lower"]
pub enum ryo_programs::load::types::ProgramsPoint::LoadAssemble  [new: "programs.load.assemble"]
pub enum ryo_programs::load::types::ProgramsPoint::Bind  [new: "programs.bind"]
pub enum ryo_programs::load::types::ProgramsPoint::BindRule  [new: "programs.bind.rule"]
impl ryo_measure::Point for ryo_programs::load::types::ProgramsPoint  [new: the stable names above]
```

## Landing-gate lines
None: no new seam or point is crossed per step. `programs.load*` is crossed per call, `programs.bind` per worker and language, and `programs.bind.rule` per rule per worker (412 rules a worker at most, never per file). Guarded instead: `startup_wall`, `startup_cpu` and the CHECK_SESSION `prep` clock hold at build 139 or better beyond the noise floor, with AllOff.

## Removed profiling code
- api.txt:163 `LoadEnv::Profile` (already under NO LONGER PUBLIC; must not come back). api.txt:140's tag still says "the operators' step ledger the load records each rule's text in (`Profile::query` ..) goes in at `new`". Replace that tag text with PROFILING-DI's. The `# DATAFLOW 29 Nov` comment (after api.txt:161) may stay as the record.
- summary.md:2 (DATAFLOW: the load records each rule's text in `Profile`), :3 ("`Profile` is handed in at construction"), :75 (`new(parse, lower, profile)`), :79 (`type Profile: ryo_operators::Profile`), :156 (`LoadService::new` a `ProfileService`).
- sheet.md:12 (`LoadEnv` injects `Profile`), :236 (`new(E::Parse, E::Lower, E::Profile)`), :473 (tree: `LoadEnv { Parse, Lower, Profile }`), :513-514 (`CALLS Profile`), :543 (`LoadEnv { Parse, Lower, Profile }`), :563 (step 5: each rule's text recorded through `Profile::query`), :603 (`LoadEnv` gains `Profile`), :809 (edges compose `LoadService::new(parse, lower, ProfileService ..)`).
- brief.md:5 (DATAFLOW: `Profile::query` per rule text), :6 (`Profile` injected through `LoadEnv`), :38 (`LoadService<E: LoadEnv> with Parse, Lower, Profile`), :42 (`Profile::query per rule text`), :54 (`Profile called per rule text` test), :87 (do not hold `Profile` as `dyn`).
- tests.tsv:40 `load_records_each_rule_text` ("load calls Profile::query once per rule"). Replace with `load_enters_its_points` (below).
- edges/measure/api.txt (design A): `impl Load for Timed<Inner>`, `impl Bind for Timed<Inner>`. They go with that listing.

## Done when
- api.txt carries every line under "Constructors after" and "Points", tagged `[changed|new: PROFILING-DI 29 Nov ..]`, with no `Profile` outside NO LONGER PUBLIC, and the listing check passes.
- `rg -n 'Profile|ledger|operators::query' crates/ryo/crates/domain/idiomatic-sh-ryo-programs/src` finds nothing.
- Tastemaker holds this crate with: `service-takes-instruments` (LoadService and BindService each take an `ryo_measure::Instruments` value in `new`), `instruments-composed-at-edge` (no real tool type and no `profile_tools` dependency in this crate), and `no-local-timing` (no clock, allocator counter, span or profiler call in this crate). Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and release `ryo`.
- Contract tests (tests.tsv rows; `load_enters_its_points` replaces `load_records_each_rule_text`): with ryo_measure's recording fixture and fixture `Parse` and `Lower`, one `load` of three rules, one refused, enters `programs.load` once with rows in 3 and out 2, and `.load.parse`, `.load.lower` and `.load.assemble` once each, in that order. One `bind` of two rules enters `programs.bind` once and `programs.bind.rule` twice. Every enter is left.
- On a `vec_metered` fastapi run with ten workers, METER lines name `programs.bind` with calls equal to the workers that opened, so L7 (row 13's frozen prepared set) has its per-worker cost on record before it is attempted. `programs.load` names L44's programs share.
- `ryo_programs` instructions within +0.2% of build 139's mapped functions on fastapi and dagster (`price-root-split.py`, `PRICE_BY_CRATE=1`, AllOff images).

## Not checked
- `Instruments`, `Point`, `Kit`, `AllOff`, the rows arguments and the profile_tools adapter names are assumed from BRIEF.md's AMENDMENT. Their exact paths belong to the measure bead. The Composition's `SyntaxParts`, `LowerParts`, `KernelsOf` and `CompareOf` are the environments and types of beads .5, .6 and .7.
- `programs.load.parse` and `programs.load.lower` time the injected collaborators from the caller's side, so they overlap with ryoql's and plan's own points (`ryoql.parse.*`, `plan.lower`). The METER rows' self time separates them only if the kit's Clock subtracts nested spans. That is the measure bead's choice.
- `programs.bind.rule` is the one point crossed per rule per worker. At 412 rules and ten workers it is about 4,000 spans a run under MeterClock: cheap, but not measured.
- Admission's per-program typing and cut (X/check_session/replay/batch.rs:149) are counted under plan's points, on the plan sheet's word that they move into `Lower::lower`. If L2's one-typing change lands in programs instead (levers.md: "`load` types each merged node once"), a `programs.load.type` point is owed.
