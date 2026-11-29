# ryo-fmx3.1.13.23.4.166.10: application/execute

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: Takes one source file and the rules already prepared for it, runs the rules that could match, and hands back that file's findings in one go (summary.md "What it does").
INJECTED TODAY: through `ScanUseCaseImpl::new(E::Screen, E::Run, E::Stores, E::Bind, E::PrepareScreens, E::Locate)` (api.txt:138), form B over `ScanEnv` (api.txt:131): `ScanEnv::Stores: ryo_table::StoreFactory + Send` (api.txt:132), `ScanEnv::Screen: ryo_screen::...::ScreenUseCase` (api.txt:133), `ScanEnv::Run: ryo_operators::Run<..> + Send + Sync` (api.txt:134), `ScanEnv::Bind: ryo_programs::Bind` (api.txt:135), `ScanEnv::PrepareScreens: ryo_screen::...::PrepareScreensUseCase` (api.txt:136), `ScanEnv::Locate: ryo_tree::Locate` (api.txt:137). `ScanEnv::Profile` is already struck (api.txt:170). The language's connection and the host and project tables come per call (`ScanInputs`, `ScanFile`), not through `new`. Crate-private concepts (`scanning`, `screening_pass`, `carrying`, `crossing_origins`, `completeness`, `file_relations`; sheet 5u) are unit services called statically.

Build 139's points here: the ledger scope per rule (`scope(.., "file")`, check_session.rs:1561), the carried-step ledger rows (finish/session.rs:620-622), and the `Clock` phases (`prepare`, `read_parse`, `screen`, `bound_proofs`, `evaluate`) taken with `thread_cpu()` around each stage of `visit`.

## Parts (one row each; every candidate considered, including the ones that stay private)
| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| `open`: the worker's set-up (screens merged, every enabled rule bound, plan merged) | crates/ryo/crates/executor/src/check_session.rs:897-914, :950-991 | worker | point | `execute.open` | in: rules bound | L7, L9 |
| host tables filled into the worker's store (`HostTables::fill`) | crates/ryo/crates/executor/src/check_session.rs:957 | worker x request | point | `execute.open.host_tables` | out: host rows | - |
| `share`: the call's shared part (binds nothing at build 139) | none at build 139 (FIXES 29 Nov seam, api.txt:63) | call | point | `execute.share` | none | L7 |
| `scan`: one file, whole | crates/ryo/crates/executor/src/check_session.rs:1009 | file | point | `execute.scan` | in: enabled rules; out: answer rows | L44 |
| the file's demand (what its rules read) | crates/ryo/crates/executor/src/check_session.rs:1019-1064 | file | point | `execute.scan.demand` | in: enabled rules | L19 |
| read and parse (the language's numbered visit) | crates/ryo/crates/executor/src/check_session.rs:1069-1147, :1621 | file | point | `execute.scan.read_parse` | out: tree elements | L26 (language's), L41 |
| the screening pass: contents screen, fill, checks screen, publish of `Answered` (M15) | crates/ryo/crates/executor/src/check_session.rs:1148-1314 | file | inject (swappable) | trait `ScreeningPass` (domain/screening_pass/interface.rs); points below | in: enabled rules; out: rules left to run | L19, L20, L21 |
| contents screen (`ScreenPass::Contents`) | crates/ryo/crates/executor/src/check_session.rs:1148-1201 | file | point | `execute.scan.contents` | in: rules; out: rules not skipped | L20 |
| fill between the passes (`fill_numbered`) | crates/ryo/crates/executor/src/check_session.rs:1202-1278, crates/ryo/crates/executor/src/reader_run/packet.rs:198 | file | point | `execute.scan.fill` | out: rows filled | L19, L20 |
| checks screen (`ScreenPass::Checks`) | crates/ryo/crates/executor/src/check_session.rs:1279-1314 | file | point | `execute.scan.checks` | in: rules; out: rules left `Run` | L20, L21 |
| publish an `Answered` rule's located nodes | crates/ryo/crates/executor/src/check_session.rs:1305, crates/ryo/crates/executor/src/finish/session.rs:546 | file x answered rule | point | `execute.scan.publish` | out: rows published | L22 |
| named relations asked of the language | crates/ryo/crates/executor/src/check_session.rs:1335-1359 | file | point | `execute.scan.named` | out: named rows | - |
| project tables for the file (`ProjectTables::file_tables`) | crates/ryo/crates/executor/src/check_session.rs:1401-1427 | file | point | `execute.scan.project_tables` | out: project rows | L39 |
| the step frame of a rule (`frame`) | crates/ryo/crates/executor/src/check_session.rs:1547, crates/ryo/crates/executor/src/finish/session.rs:398 | file x rule | point | `execute.rule.frame` | none | L19 |
| partial coverage of a rule (`partial_of`, `contract.report`; Completeness) | crates/ryo/crates/executor/src/check_session.rs:1476-1512 | file x rule (only with partial reads) | point | `execute.rule.coverage` | in: partial reads | - |
| one rule evaluated (`pair`; build 139's ledger scope) | crates/ryo/crates/executor/src/check_session.rs:1561, :1590, crates/ryo/crates/executor/src/finish/session.rs:412 | file x rule | point | `execute.rule.evaluate` | out: rows emitted | L44 |
| a cut rule's contribution carried (`contribute`; Carrying) | crates/ryo/crates/executor/src/check_session.rs:1563, crates/ryo/crates/executor/src/check_session/frontier.rs:61 | file x cut rule | point | `execute.rule.carry` | out: rows carried | L36 (plan's), L39 |
| one carried step gathered (`gather`; build 139's `carried-<i>` rows) | crates/ryo/crates/executor/src/finish/session.rs:573, :620-622 | carried step | point | `execute.carry.gather` | out: rows of the step | L36 |
| reachable partials of a cut rule | crates/ryo/crates/executor/src/check_session.rs:1566, crates/ryo/crates/executor/src/finish/session.rs:457 | file x cut rule with partials | point | `execute.rule.reachable_partials` | none | - |
| covered-empty proof | crates/ryo/crates/executor/src/check_session.rs:1592, crates/ryo/crates/executor/src/finish/session.rs:447 | file x rule with partials | point | `execute.rule.covered_empty` | none | - |
| locate a rule's report | crates/ryo/crates/executor/src/check_session.rs:1437 | file x rule | point | `execute.rule.locate` | in: rows located | - |
| locate one row | crates/ryo/crates/executor/src/check_session.rs:1439 | row | none: per-row | - | - | - |
| decode a filled node cell (`file_node`) | crates/ryo/crates/executor/src/reader_run/packet.rs:51 | cell | none: per-cell | - | - | - |
| line count of the file (host relation) | crates/ryo/crates/executor/src/check_session.rs:1385 | byte | none: per-element | covered by `execute.scan` | - | - |
| `close` | none at build 139 (the worker's state drops) | worker | point | `execute.close` | none | - |
| `Dictionary::seeded` (the worker's own words over the shared declared words; symbols' locked spec) | crates/ryo/crates/executor/src/check_session/project.rs:291 | worker | point | `execute.open.seeded` (`OpenSeeded`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: words | L7, L8 |
| `FileTree::default` (one tree per worker; tree's locked spec) | crates/ryo/crates/language/src/domain/node_table/types.rs:13 | worker | point | `execute.open.tree` (`OpenTree`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | - |
| `Dictionary::clear` (the worker's layer between files) | crates/ryo/crates/language/src/domain/facts/service.rs:140 | file | point | `execute.scan.clear` (`ScanClear`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | - |
| `Locate::next_file` (the line starts cleared for the next file; tree's locked spec) | crates/ryo/crates/core/src/inbound/use_cases/lint/coordinates.rs:11 | file | point | `execute.scan.next_file` (`ScanNextFile`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | - | - |
| `Dictionary::freeze` (the declared words frozen once per call, in `share`) | crates/ryo/crates/language/src/domain/facts/service.rs:36 | call | point | `execute.share.freeze` (`ShareFreeze`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: words | - |
| `Terms::declared_terms` (every declared term, interned into the shared words; relations' locked spec) | crates/ryo/crates/relations/src/domain/terms/service.rs:109 | call | point | `execute.share.declared_terms` (`ShareDeclaredTerms`) [changed: RECHECK-SHARED 29 Nov: decision 2: the callers place points at the once-per-worker, per-file and per-call calls of symbols, tree and relations that their locked specs (profiling-beads/2-tree.md, 3-symbols.md, 4-relations.md) assign them] | out: terms | - |

## Constructors after
```
pub fn ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl::new(E::ScreeningPass, E::Run, E::Stores, E::Bind, E::PrepareScreens, E::Locate, E::Instruments) -> Self where E: ryo_execute::inbound::use_cases::scan::use_case::ScanEnv  [changed: PROFILING-DI 29 Nov: + `E::Instruments` (the kit, B and its AMENDMENT); `E::Screen` moves into the injected `E::ScreeningPass`, which calls the screen twice with the fill between (M15, unchanged), so the pass can be swapped (levers L19, L20, L21); it builds its crate-private services from clones of the kit; was `new(E::Screen, E::Run, E::Stores, E::Bind, E::PrepareScreens, E::Locate)`]
pub type ryo_execute::inbound::use_cases::scan::use_case::ScanEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: the kit every service of the scan takes; `AllOff` in the product and every gate image]
pub type ryo_execute::inbound::use_cases::scan::use_case::ScanEnv::ScreeningPass: ryo_execute::domain::screening_pass::interface::ScreeningPass<<Self::Stores as ryo_table::StoreFactory>::Store>  [new: PROFILING-DI 29 Nov: the per-file screening pass, swappable]
pub type ryo_execute::inbound::use_cases::scan::use_case::ScanEnv::Screen: ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase  -- PROFILING-DI 29 Nov: held by `ScreeningPassService`, not by the scan use case
pub struct ryo_execute::domain::screening_pass::service::ScreeningPassService<Sc, I>  [new: PROFILING-DI 29 Nov: was the crate-private `ScreeningPassService` (sheet 5u, PICKS 29 Nov pick 2)]
pub fn ryo_execute::domain::screening_pass::service::ScreeningPassService::new(Sc, I) -> Self where Sc: ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase, I: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov]
impl<S: ryo_table::Tables, Sc: ryo_screen::inbound::use_cases::screen::interface::ScreenUseCase, I: ryo_measure::Instruments> ryo_execute::domain::screening_pass::interface::ScreeningPass<S> for ryo_execute::domain::screening_pass::service::ScreeningPassService<Sc, I>  [new: PROFILING-DI 29 Nov]
```
Crate-private, not on the listing (rule `service-takes-instruments`): `ScanningService`, `CarryingService`,
`CrossingOriginsService`, `CompletenessService`, `FileRelationsService` each gain `pub(crate) fn new(I) -> Self where I:
ryo_measure::Instruments`, built by `ScanUseCaseImpl::new` from a clone of `E::Instruments`.  [superseded: RECHECK-SHARED 29 Nov: PATTERN.md section 9 rule 1: a service keeps the kit and "hands a clone to nothing it builds"; these crate-private services take no kit, and the points are entered by the holder that calls them (the crate's api.txt and sheet say so)]

## Traits added
```
pub trait ryo_execute::domain::screening_pass::interface::ScreeningPass<S: ryo_table::Tables>: Send + Sync  [new: PROFILING-DI 29 Nov: one file's screening: contents screen, the fill between, checks screen, `Answered` rows published (build 139's check_session.rs:1148-1314, M15); CROSSED: per file]
pub fn ryo_execute::domain::screening_pass::interface::ScreeningPass::pass(&self, &ryo_execute::ScanFile<'_>, &mut ryo_execute::ScanScratch<'_, S>) -> ryo_execute::ScreenedFile  [new: PROFILING-DI 29 Nov: fills into the scratch's per-file inputs (fill on first use stays in the scratch's `FileInputs`); CROSSED: per file]
pub struct ryo_execute::ScreenedFile  [new: PROFILING-DI 29 Nov: opaque (private fields): the rules left to run with their verdicts and the published `Answered` rows of one file, build 139's `active` and `certified` (check_session.rs:1199, :1307)]
```

## Composition (the edge)
```rust
// product and every gate image
struct ScanWiring;
impl ScanEnv for ScanWiring {
    type Instruments = ryo_measure::AllOff;
    type ScreeningPass = ScreeningPassService<ScreenUseCaseImpl<ClausesService<AllOff>, WitnessRunService<AllOff>, AllOff>, AllOff>;
    type Run = /* operators' Run over the store, as its bead composes it, with AllOff */;
    type Stores = ryo_store::Stores; type Bind = /* programs' BindService */;
    type PrepareScreens = PrepareScreensUseCaseImpl<PriceService<AllOff>, AllOff>; type Locate = ryo_tree::LocateService;
}
let instruments: ryo_measure::AllOff = ryo_measure::Kit::all_off();
let screen = ScreenUseCaseImpl::new(ClausesService::new(instruments.clone()), WitnessRunService::new(instruments.clone()), instruments.clone());
let scan = ScanUseCaseImpl::<ScanWiring>::new(
    ScreeningPassService::new(screen, instruments.clone()),
    run, stores, bind,
    PrepareScreensUseCaseImpl::new(PriceService::new(instruments.clone()), instruments.clone()),
    ryo_tree::LocateService::default(),  // [changed: RECHECK-SHARED 29 Nov: N49: `LocateService<I>::new(I)` takes the kit; the edges compose `LocateService::new(kit.clone())`]
    instruments.clone(),
);

// *_metered images: the same lines with `type Instruments = profile_tools::AllOn` and
let instruments = profile_tools::Kit::all_on();
```

## Points (the crate's point type, api.txt form)
```
pub enum ryo_execute::ExecutePoint  -- SURFACE private: no use case names it; src/domain/scanning/types.rs  [new: PROFILING-DI 29 Nov]
pub enum ryo_execute::ExecutePoint::Open  -- "execute.open"  [new]
pub enum ryo_execute::ExecutePoint::OpenHostTables  -- "execute.open.host_tables"  [new]
pub enum ryo_execute::ExecutePoint::Share  -- "execute.share"  [new]
pub enum ryo_execute::ExecutePoint::Scan  -- "execute.scan"  [new]
pub enum ryo_execute::ExecutePoint::ScanDemand  -- "execute.scan.demand" (build 139's `Clock.prepare` per file)  [new]
pub enum ryo_execute::ExecutePoint::ScanReadParse  -- "execute.scan.read_parse" (build 139's `Clock.read_parse`)  [new]
pub enum ryo_execute::ExecutePoint::ScanContents  -- "execute.scan.contents" (build 139's `Clock.screen`, first part)  [new]
pub enum ryo_execute::ExecutePoint::ScanFill  -- "execute.scan.fill"  [new]
pub enum ryo_execute::ExecutePoint::ScanChecks  -- "execute.scan.checks" (build 139's `Clock.bound_proofs`)  [new]
pub enum ryo_execute::ExecutePoint::ScanPublish  -- "execute.scan.publish"  [new]
pub enum ryo_execute::ExecutePoint::ScanNamed  -- "execute.scan.named"  [new]
pub enum ryo_execute::ExecutePoint::ScanProjectTables  -- "execute.scan.project_tables"  [new]
pub enum ryo_execute::ExecutePoint::RuleFrame  -- "execute.rule.frame"  [new]
pub enum ryo_execute::ExecutePoint::RuleCoverage  -- "execute.rule.coverage"  [new]
pub enum ryo_execute::ExecutePoint::RuleEvaluate  -- "execute.rule.evaluate" (build 139's ledger scope "file", check_session.rs:1561)  [new]
pub enum ryo_execute::ExecutePoint::RuleCarry  -- "execute.rule.carry"  [new]
pub enum ryo_execute::ExecutePoint::CarryGather  -- "execute.carry.gather" (build 139's `carried-<i>` ledger rows)  [new]
pub enum ryo_execute::ExecutePoint::RuleReachablePartials  -- "execute.rule.reachable_partials"  [new]
pub enum ryo_execute::ExecutePoint::RuleCoveredEmpty  -- "execute.rule.covered_empty"  [new]
pub enum ryo_execute::ExecutePoint::RuleLocate  -- "execute.rule.locate"  [new]
pub enum ryo_execute::ExecutePoint::Close  -- "execute.close"  [new]
impl core::convert::From<ryo_execute::ExecutePoint> for ryo_measure::MeterPoint  -- SURFACE private  [new]
```

## Landing-gate lines
- `execute.scan` and its eight `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `execute.open`, `execute.open.host_tables`, `execute.share`, `execute.close` are once per worker or call: held by the crate's own G1 row.

## Removed profiling code
- `ScanEnv::Profile` (api.txt:170): already struck, but its reason says the stages come from "the edge's `Timed<T>` around the injected collaborators"; under B they come from the kit inside the crate. The `new` tag at api.txt:138 ("six collaborators; `E::Profile` gone") becomes seven with `E::Instruments`. The DATAFLOW comments at api.txt:149, :165-167 (`Profile`, `ProfileService::new()` through `ScanEnv::Profile`), summary.md:3, brief.md:3 (`ScanEnv` gains `Profile`), brief.md:6 (`Profile::scope` per rule step) and sheet.md:664 (5df "`CALLS` `Profile`") all go: the scope is `execute.rule.evaluate`.
- `ScanClocks { read_parse, screen, evaluate }`, `ThreadSeconds` and `ScanCounters.clocks` (api.txt:92-94; summary.md:46; moves.tsv:23) and the `cpu-time` dependency with the moved `thread_cpu` (moves.tsv:8, :112 from crates/ryo/crates/executor/src/bench_support.rs; brief.md:5, :10, :35, :36, :75, :80; sheet.md:5, :7 and the other `ScanClocks`/`bench-hooks`/`cpu-time` lines 498, 543-544, 604, 906, 911, 936, 966, 993, 1005-1006): rule `no-local-timing` forbids an engine crate's own clock. The `execute.scan.*` points sit at the same boundaries (build 139's `thread_cpu()` at crates/ryo/crates/executor/src/check_session.rs:997, :1069, :1148, :1279, :1374, :1611), so lever L18 ("phase clocks only when asked") is met by `AllOff`. The counts in `ScanCounters` (six `RuleCount`s, `step_runs`, `nodes_made`) stay.
- Build 139 sites not moved: the ledger scope (crates/ryo/crates/executor/src/check_session.rs:1561), the carried-step ledger rows (crates/ryo/crates/executor/src/finish/session.rs:620-622), every `thread_cpu()` around `visit`'s stages, and the `VEC_STEP_TIME` print of `SHARED_STEPS` (crates/ryo/crates/executor/src/check_session.rs:1653).

## Done when
- IMPORTS gains `measure` (11 crates): `cargo tree -p idiomatic-sh-ryo-execute -e normal --depth 1 --prefix none | sort -u` lists the crate, the 10 crates of brief.md 3, `idiomatic-sh-ryo-measure` and rustc-hash; no `cpu-time`, no `profile_tools`.
- `git grep -n -E 'thread_cpu|cpu_time|Instant::now|ScanClocks|ThreadSeconds|VEC_STEP_TIME|Profile\b' -- crates/ryo/crates/application/idiomatic-sh-ryo-execute` prints nothing.
- `cargo test -p idiomatic-sh-ryo-execute --features fixtures` passes, including `every_execute_point_is_entered_and_left` (a worker opened, two files scanned, one with a cut rule and one with a partial read, over measure's recording fixture kit: every `ExecutePoint` entered and left) and a `ScreeningPass` fixture swapped in through `ScanEnv` that `scan` calls once per file.
- The listing check: the built crate's public API equals api.txt with "Constructors after" and "Traits added" applied, `ScanEnv::Screen` gone and `ScanCounters` without `clocks`.
- Tastemaker (`tm check crates/application/idiomatic-sh-ryo-execute`, tree-built tm) exits 0 with the rules that hold this crate: `service-takes-instruments` (`ScanUseCaseImpl` through `E::Instruments`, `ScreeningPassService`, the five crate-private services), `instruments-composed-at-edge`, `no-local-timing`.
- Gate G4: 0 real-tool symbols in `tm`, `vec`, `vec_ts`, `vec_rust` and the release `ryo`.
- `PRICE_BY_CRATE=1` price-root-split for fastapi and dagster: the `ryo_execute` row within +0.2% of build 139 with AllOff.

## Not checked
- UNRESOLVED (owner): dropping `ScanClocks` empties the `CHECK_SESSION live` keys `read_parse`, `first`, `second` in every gate image (they compose `AllOff`); benchmarks decision 8, mechanisms.md M18 (REVERT: clocks in every build) and profiling.md P3/N3 assume them. Recommended: accept; the `*_metered` images print the same three figures from `execute.scan.read_parse`, `execute.scan.contents` + `execute.scan.checks` and `execute.rule.*`, and the judged gate cells (wall, CPU, RSS, heap) never read them. lint's and sdk's pages, which sum the clocks, change with it (their beads).  [superseded: RECHECK-SHARED 29 Nov: settled by O8 (profiling.md section 7, decided 29 Nov by the coordinator): the clocks behind `ScanClocks` are read through the kit's RunCounters slot, and the product and gate images compose `ryo_scheduler::GateKit`, so `read_parse`, `first`, `second` print as build 139]
- Moving `E::Screen` into `ScreeningPassService` changes lint's and the edges' composition of execute (their beads) and execute's tests (`ScanUseCaseImpl::<TestEnv>::new(fake_screen, ..)` becomes a fake pass or the real pass over a fake screen).
- `ScreenedFile` and `ScreeningPass` make the screening pass public only to swap it; whether the fill on first use (`FileInputs`, L19) needs a seam of its own beside the pass was not decided here.
- Names of the kit (`Instruments`, `Kit::all_off`, `AllOff`, `MeterPoint`, `profile_tools::Kit::all_on`, `AllOn`) follow BRIEF.md's AMENDMENT; domain/measure/api.txt (15:13) still lists the `Meter` form, and tools/profile_tools has no listing.
- No point's cost is measured.
