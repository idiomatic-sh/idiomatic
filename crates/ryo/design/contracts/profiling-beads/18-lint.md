# ryo-fmx3.1.13.23.4.166.18: inbound/lint

SIMPLER and ADAPTERS 29 Nov (owner: "yes you've amde it too comoplex simplify it"; "the "feature flags" should be different adapters passed in"): this locked spec reads with the one-trait design (profiling.md, top): "the kit" is the injected `I: Instruments` adapter, `Kit::all_off()`/`AllOff` is `InstrumentsOff`, a real tool is a `ryo_profile` adapter passed by an edge (no `profile` feature, no `with_<tool>`, no `RunCounters` slot, no `thread_cpu` read in an engine crate). [changed: SIMPLER 29 Nov: owner "simplify it"] [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]


[superseded: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and gate images compose `AllOff` (every slot Off, RunCounters included); `GateKit` is withdrawn; `ThreadCpuClock` and every real tool live in the published crate `ryo_profile` (outbound/profile, OPT-IN 29 Nov: "they can turn it on if they want sure but the default must not be that"); profiling.md O9, O10 and section 1.7 govern where this page says otherwise; this page is kept as the record]
OWNS: one run of rule requests over files, answered per request (`lint`) or as one finished table (`rows`): it takes a list of lint requests, runs them all as one job and hands back one report, or one refusal, per request, in the order they were asked.
INJECTED TODAY (inbound/lint/api.txt as of 29 Nov 15:05):
- `LintUseCaseImpl::new(LintPorts<E>) -> Self where E: LintEnv` (api.txt:183). `LintPorts<E>` (api.txt:181) holds these fields:
  - `languages: Arc<dyn ryo_language::LanguagePort>`
  - `load: Arc<dyn ryo_lint::LoadPort>`
  - `population: Arc<dyn ProjectPopulationUseCase<<E::Scan as ScanWorkers>::Store>>`
  - `scan: E::Scan`
  - `receive: E::Receive`
  - `cross_file: E::CrossFile`
  - `disk_corpus: Box<dyn Fn(&RootPath, Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>`
  - `given_corpus: Box<dyn Fn(Vec<CorpusFile>) -> Box<dyn CorpusPort> + Send + Sync>`
  - `globs: Arc<dyn ryo_lint::PathGlobsPort>`
  - `cache: Arc<dyn ryo_cache::..::CachePort>`
  - `refusal: Arc<dyn ryo_lint::RefusalPort>`
  - `scheduler: Arc<dyn ryo_scheduler::SchedulerPort>`
  - `spread: E::Spread`
  - `workers: ryo_scheduler::WorkerCount`
- `LintEnv` (api.txt:186-190) has the associated types `Scan`, `Receive`, `CrossFile` and `Spread`. Its `Profile` slot is already NO LONGER PUBLIC (api.txt:244).
- `RowsUseCaseImpl::new(RowsPorts<E>) -> Self where E: LintEnv` (api.txt:193). `RowsPorts<E>` (api.txt:191) holds `{ lint: LintPorts<E>, memory: Arc<dyn ryo_lint::MemoryPort> }`.
- Adapters made by the edge: `outbound::load::factory::programs<L: ryo_programs::Load>(L)`, `outbound::path_globs::factory::globset()` and `outbound::memory::factory::sysinfo(MemoryBudget)`.
- The private concepts `Admit`, `Route` and `Decode` (src/domain/{admit,route,decode}/service.rs; sheet 5t) are built inside the crate with no collaborator.

## Parts (one row each; every candidate considered, including the ones that stay private)
TIP paths are under `crates/ryo/crates/`. `E` = `sdk/src/resources/linter/lint/session/entry.rs`; `X` = `executor/src/check_session`.

| Point or part | Today's code (TIP path:line) | Crossed per | Decision | Point name / trait | Rows counted | Lever ids (levers.md) |
|---|---|---|---|---|---|---|
| the `lint` call (sheet 5b, steps 1-9) | sdk/src/resources/linter/lint/session/entry.rs:37 (`execute_round`) | call | point | `lint.lint` (`LintPoint::Lint`) | in: requests; out: reports | L1, L42 |
| the `rows` call (query run) | sdk/src/resources/linter/lint/session/entry.rs:16 (`execute_rows`) | call | point | `lint.rows` (`LintPoint::Rows`) | in: queries; out: rows counted (`total`) | L45 |
| memory checks before and after the run | sdk/src/resources/linter/lint/rows.rs:33 (port built; checks :36-47) | call (twice) | point | `lint.rows.memory` (`LintPoint::Memory`) | - | - |
| step 1, admit one request (root, language, host relations, parameters) | sdk/src/resources/linter/lint/session/entry.rs:477 (`admit`) | request | point | `lint.lint.admit` (`LintPoint::Admit`) | in: rules of the request | L1 |
| admission's parallel parameter typing (128 rules or more) | sdk/src/resources/linter/lint/session/entry.rs:614 (`jobs::run` over chunks) | worker chunk | point | `lint.lint.admit_chunk` (`LintPoint::AdmitChunk`) | in: rules of the chunk | L1 |
| glob compile, memoised per distinct glob list | sdk/src/resources/linter/lint/session/entry.rs:302 (`globs`) | request | point | `lint.lint.globs` (`LintPoint::Globs`) | - | L40 |
| one path tested against a compiled glob set | sdk/src/resources/linter/lint/session/call_cache.rs:77 (`matches`) | per path | none: per-element | - | - | - |
| path selection (`PathGlobsPort::select`) | sdk/src/resources/linter/lint/session/call_cache.rs:161 (`files`) | rule | inject (swappable) | `ryo_lint::PathGlobsPort` (already injected, `LintPorts.globs`) | - | L40 |
| step 2, kept-scope read and lookup | sdk/src/resources/linter/lint/session/entry.rs:585 (`request_inputs`); :294 (`use_cache`) | request | point | `lint.lint.kept` (`LintPoint::Kept`) | out: files that hit | L38 |
| one record's lookup inside step 2 | sdk/src/resources/linter/lint/session/entry.rs:660 (`lookup_in` per rule) | rule | none: per-element | - | - | L38 |
| the cache port | sdk/src/resources/linter/lint/session/entry.rs:113 (`publish`; the store under it) | call | inject (swappable) | `ryo_cache::..::CachePort` (already injected, `LintPorts.cache`) | - | L37, L38 |
| step 3, one load of every remaining rule | sdk/src/resources/linter/lint/session/entry.rs:605 (`prepare_rules`, under the `compile` span at :604) | call | point | `lint.lint.load` (`LintPoint::Load`) | in: distinct rules; out: programs | L1, L2 |
| the load port | sdk/src/resources/linter/lint/session/entry.rs:605 | call | inject (swappable) | `ryo_lint::LoadPort` (already injected, `LintPorts.load`) | - | L2, L3, L4 |
| step 5, number versions, enabled rules, shard by size times requests | executor/src/check_session/worker.rs:107 (grouping by path; sharding :127-136) | call | point | `lint.lint.route` (`LintPoint::Route`) | in: file versions; out: shards | L44 |
| step 6, one worker job (open, per-file read, scan, receive, close) | executor/src/check_session/worker.rs:137 (the job closure) | worker job | point | `lint.lint.job` (`LintPoint::Job`) | in: files of the job; out: answer rows kept | L44 |
| one file's read inside the job (`CorpusPort::read`) | executor/src/check_session.rs:996 (the per-file loop the job drives) | file | point | `lint.lint.read` (`LintPoint::Read`) | - | L38, L40 |
| a request's host tables made once per job (`RequestHosts::fill`) | executor/src/check_session/hosted.rs:163 (build 139's ledger point `ids-bind-tables`) | request per job | point | `lint.lint.host_tables` (`LintPoint::HostTables`) | out: host rows | - |
| one host row, and one host cell, written | executor/src/check_session/hosted.rs:93 (rows); :98 (cells) | per row / per cell | none: per-row | - | - | - |
| the scan, receive and cross-file use cases | executor/src/check_session/worker.rs:137 | file / job / call | inject (swappable) | `LintEnv::{Scan, Receive, CrossFile}` (already injected) | - | L7, L9 |
| step 7, the cross-file run | executor/src/check_session/replay/batch.rs:552 (`finish_projects`) | call | point | `lint.lint.cross_file` (`LintPoint::CrossFile`) | in: requests with cross-file rules | L10, L11, L39 |
| step 8, write kept records and keep | sdk/src/resources/linter/lint/session/entry.rs:113 (`publish`) | call | point | `lint.lint.keep` (`LintPoint::Keep`) | out: records written | L37, L38 |
| step 9, decode one request's answer rows into findings | sdk/src/resources/linter/lint/session/entry.rs:726 (`deliver`) | request | point | `lint.lint.decode` (`LintPoint::Decode`) | in: answer rows; out: findings | L43 |
| step 9, one parallel decode chunk (128 rules or more) | sdk/src/resources/linter/lint/session/entry.rs:826 (`render_chunk`) | worker chunk | point | `lint.lint.decode_chunk` (`LintPoint::DecodeChunk`) | in: answer rows; out: findings | L43 |
| one answer row decoded | sdk/src/resources/linter/lint/session/entry.rs:845 (`for row in receipt.rows`) | per row | none: per-row | - | - | L43 |
| a refused rule's validate call | sdk/src/resources/linter/lint/session/entry.rs:200 | refused rule | inject (swappable) | `ryo_lint::RefusalPort` (already injected, `LintPorts.refusal`) | - | - |
| the thread-local session on the owner thread (M19) | sdk/src/resources/linter/lint/entry.rs:62 (`on_owner`) | call | inject (swappable) | `ryo_scheduler::SchedulerPort` (already injected) | - | L42 |

Run counters build 139 prints are kept as they are (channel D; benchmarks decision 8), and none of them is a point:
- `print_measurement` (sdk/src/resources/linter/lint/session/measure.rs:47) and `measure` (crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:320);
- the `ryo::node_counters` event (crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405).

## Constructors after
```
pub type ryo_lint::inbound::use_cases::lint::use_case::LintEnv::Instruments: ryo_measure::Instruments  [new: PROFILING-DI 29 Nov: the kit, one more collaborator of the environment (form B); the edge's marker type names `ryo_measure::AllOff` in product and gate builds and the real kit in the *_metered images]
pub struct ryo_lint::inbound::use_cases::lint::use_case::LintPorts<E: ryo_lint::inbound::use_cases::lint::use_case::LintEnv> { pub languages: .., pub load: .., pub population: .., pub scan: E::Scan, pub receive: E::Receive, pub cross_file: E::CrossFile, pub disk_corpus: .., pub given_corpus: .., pub globs: .., pub cache: .., pub refusal: .., pub scheduler: .., pub spread: E::Spread, pub workers: ryo_scheduler::WorkerCount, pub instruments: E::Instruments }  [changed: PROFILING-DI 29 Nov: + `instruments: E::Instruments`; every other field as api.txt:181]
pub fn ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl::new(ryo_lint::inbound::use_cases::lint::use_case::LintPorts<E>) -> Self where E: ryo_lint::inbound::use_cases::lint::use_case::LintEnv  [changed: PROFILING-DI 29 Nov: the text is unchanged; the kit arrives in `LintPorts.instruments`, is kept, and a clone goes to each private concept service it builds (below)]
pub fn ryo_lint::inbound::use_cases::rows::use_case::RowsUseCaseImpl::new(ryo_lint::inbound::use_cases::rows::use_case::RowsPorts<E>) -> Self where E: ryo_lint::inbound::use_cases::lint::use_case::LintEnv  [changed: PROFILING-DI 29 Nov: the text is unchanged; one kit, `ports.lint.instruments`, shared with the inner `LintUseCaseImpl` it builds]
pub(crate) fn ryo_lint::domain::admit::service::AdmitService::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: pub(crate), so not on the listing; `service-takes-instruments` holds it: was built with no collaborator]
pub(crate) fn ryo_lint::domain::route::service::RouteService::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: as AdmitService]
pub(crate) fn ryo_lint::domain::decode::service::DecodeService::new(I) -> Self where I: ryo_measure::Instruments  [changed: PROFILING-DI 29 Nov: as AdmitService]
```
The adapter factories do not change: `programs(L)`, `globset()` and `sysinfo(MemoryBudget)` are measured at the caller's points (`Load`, `Globs`, `Memory`). The load's own work is measured inside programs, through the kit programs' `LoadService::new` takes (its bead).

## Traits added
None. The crate uses `ryo_measure::Instruments` and adds no trait of its own.

## Composition (the edge)
```rust
// in the SDK's and the command line's marker type (sheet 5r): one more associated type
impl LintEnv for SdkLint { type Scan = ScanUseCaseImpl<SdkScan>; type Receive = ReceiveUseCaseImpl<..>; type CrossFile = CrossFileUseCaseImpl<..>;
    type Spread = SpreadUseCaseImpl<..>; type Instruments = ActiveInstruments; }  // [superseded: RECHECK-SHARED 29 Nov: O8: the product and gate compose `ryo_scheduler::GateKit` (`Kit::all_off().with_run_counters(thread_cpu())`), not `AllOff`; the `*_metered` images pass the real kit through `Linter::instrumented` (settlement 6); no `metered` feature, no `ActiveInstruments`]
// product and gate (feature `metered` off):  type ActiveInstruments = ryo_measure::AllOff;  // [superseded: RECHECK-SHARED 29 Nov: O8: the product and gate compose `ryo_scheduler::GateKit` (`Kit::all_off().with_run_counters(thread_cpu())`), not `AllOff`; the `*_metered` images pass the real kit through `Linter::instrumented` (settlement 6); no `metered` feature, no `ActiveInstruments`]
let instruments: ActiveInstruments = ryo_measure::Kit::all_off();  // [superseded: RECHECK-SHARED 29 Nov: O8: the product and gate compose `ryo_scheduler::GateKit` (`Kit::all_off().with_run_counters(thread_cpu())`), not `AllOff`; the `*_metered` images pass the real kit through `Linter::instrumented` (settlement 6); no `metered` feature, no `ActiveInstruments`]
// *_metered images (feature `metered` on):  type ActiveInstruments = profile_tools::instruments::types::MeteredKit;  // [superseded: RECHECK-SHARED 29 Nov: O8: the product and gate compose `ryo_scheduler::GateKit` (`Kit::all_off().with_run_counters(thread_cpu())`), not `AllOff`; the `*_metered` images pass the real kit through `Linter::instrumented` (settlement 6); no `metered` feature, no `ActiveInstruments`]
let instruments: ActiveInstruments = profile_tools::instruments::factory::metered();  // [superseded: RECHECK-SHARED 29 Nov: O8: the product and gate compose `ryo_scheduler::GateKit` (`Kit::all_off().with_run_counters(thread_cpu())`), not `AllOff`; the `*_metered` images pass the real kit through `Linter::instrumented` (settlement 6); no `metered` feature, no `ActiveInstruments`]
let lint = LintUseCaseImpl::new(LintPorts { /* the fields of api.txt:181 */, instruments: instruments.clone() });
let rows = RowsUseCaseImpl::new(RowsPorts { lint: LintPorts { /* .. */, instruments: instruments.clone() }, memory: Arc::new(sysinfo(budget)) });
```
Every other service in the composition gets its own `instruments.clone()` (scan, receive, cross-file, load, validate). It is one kit per process (bead .20).

## Points (the crate's point type, api.txt form)
```
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint  [new: PROFILING-DI 29 Nov: lint's typed points; never a bare string at a call site]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Lint  [new: PROFILING-DI 29 Nov: "lint.lint"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Rows  [new: PROFILING-DI 29 Nov: "lint.rows"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Memory  [new: PROFILING-DI 29 Nov: "lint.rows.memory"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Admit  [new: PROFILING-DI 29 Nov: "lint.lint.admit"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::AdmitChunk  [new: PROFILING-DI 29 Nov: "lint.lint.admit_chunk"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Globs  [new: PROFILING-DI 29 Nov: "lint.lint.globs"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Kept  [new: PROFILING-DI 29 Nov: "lint.lint.kept"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Load  [new: PROFILING-DI 29 Nov: "lint.lint.load"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Route  [new: PROFILING-DI 29 Nov: "lint.lint.route"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Job  [new: PROFILING-DI 29 Nov: "lint.lint.job"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Read  [new: PROFILING-DI 29 Nov: "lint.lint.read"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::HostTables  [new: PROFILING-DI 29 Nov: "lint.lint.host_tables"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::CrossFile  [new: PROFILING-DI 29 Nov: "lint.lint.cross_file"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Keep  [new: PROFILING-DI 29 Nov: "lint.lint.keep"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::Decode  [new: PROFILING-DI 29 Nov: "lint.lint.decode"]
pub enum ryo_lint::inbound::use_cases::lint::types::LintPoint::DecodeChunk  [new: PROFILING-DI 29 Nov: "lint.lint.decode_chunk"]
impl core::convert::From<ryo_lint::inbound::use_cases::lint::types::LintPoint> for ryo_measure::PointName  [new: PROFILING-DI 29 Nov: a const match to the names above]
impl core::clone::Clone, core::marker::Copy, core::fmt::Debug, core::cmp::PartialEq, core::cmp::Eq for ryo_lint::inbound::use_cases::lint::types::LintPoint  [new: PROFILING-DI 29 Nov: derived]
```
Outcomes go through `instruments.outcome(point, OutcomeName(..))`: `refused` at `Admit` and `Load`, `found` and `missing` at `Kept`.

## Landing-gate lines
- `lint.lint.read` (per file, the finest of lint's points): +0.2% instructions or less against build 139 on fastapi and dagster, with AllOff.
- `lint.lint.job`, `lint.lint.host_tables`, `lint.lint.admit_chunk` and `lint.lint.decode_chunk` (per worker job or chunk): covered by the same G1 line for `ryo_lint`. No per-step seam is new in lint.

## Removed profiling code
- `pub struct ryo_lint::LintRound { pub reports, pub ledger: ryo_operators::profile::types::LedgerLines }` (api.txt:243, already NO LONGER PUBLIC). `lint` answers the reports.
- `pub type ryo_lint::..::LintEnv::Profile: ryo_operators::Profile + Send + Sync` (api.txt:244), and `LintPorts.profile: E::Profile` (brief.md:4, RECONCILE line). Both are gone; `LintEnv::Instruments` takes their place.
- `# DATAFLOW 29 Nov: this crate CALLED ryo_operators::profile::interface::Profile` (api.txt:239). The flush at crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:407 (`ryo_executor::finish::operators::flush()`) is not moved.
- `ryo_operators::RuleOrdinal (PROFILING 29 Nov, O2: Profile gone)` (api.txt:208): only its note goes; `RuleOrdinal` stays.
- The design-A text in api.txt:243-244 ("per-operator and per-stage CPU .. come from the edge's `Timed<T>` around the injected collaborators (edges/measure)"). Lint now measures itself through the kit, and nothing wraps it.
- Sheet 5b step 9 ("flush the operators' ledger (`Profile::flush`, crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:407) and hand its lines back ..") and the summary's line "Lint also calls the operators' `Profile` (`flush` once per round ..)".
- Build 139, not moved: the ledger point at crates/ryo/crates/executor/src/check_session/hosted.rs:163-167 (now `LintPoint::HostTables`) and the `compile` tracing span at crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:604 (now `LintPoint::Load`, whose trace tool gives viewers the same span).

## Done when
- `grep -c 'LintEnv::Instruments: ryo_measure::Instruments' inbound/lint/api.txt` prints 1. `grep -c 'pub instruments: E::Instruments' inbound/lint/api.txt` prints 1. `grep -cE 'LintPoint::[A-Za-z]+  \[new' inbound/lint/api.txt` prints 16.
- `git grep -nE 'Profile|LedgerLines|operators::flush|Timed' -- crates/ryo/crates/inbound/idiomatic-sh-ryo-lint/src` prints nothing.
- `cargo tree -p idiomatic-sh-ryo-lint -e normal,dev | grep -c idiomatic-sh-profile-tools` prints 0.
- `cargo test -p idiomatic-sh-ryo-lint lint_enters_every_point`. It builds the use case over fixtures with `RecordingKit`, runs one `lint` over the fake language (two files, one cross-file rule, a kept cache) and one `rows`, and `ryo_measure::fixtures::contract::reports_every_point` passes for all 16 `LintPoint`s.
- `cargo test -p idiomatic-sh-ryo-lint lint_with_all_off_answers_as_before`: the same reports, byte for byte, as with `RecordingKit`.
- `tm check` over `crates/ryo/crates/inbound/idiomatic-sh-ryo-lint` reports 0 violations of three rules:
  - `service-takes-instruments`: `AdmitService`, `RouteService`, `DecodeService`, and the use cases through `LintEnv::Instruments`.
  - `instruments-composed-at-edge`: no `profile_tools` path and no non-Off slot named in the crate.
  - `no-local-timing`: no `Instant`, `cpu_time`, `thread_cpu` or `tracing::span!` outside the kit. This line depends on the conflict under "Not checked".
- `for p in fastapi dagster hono ripgrep; do PRICE_BY_CRATE=1 MECH_PROJECT=$p python3 /workspaces/ryo-poc-evidence/next/build/one-engine/scripts/price-root-split.py "$(git rev-parse --short=9 HEAD)" || echo "BREACH $p"; done` prints a `CRATE ryo_lint` line within +0.2% for each and no BREACH line.
- The metered `vec` run on fastapi (bead .23) prints a `METER\tclock\tlint.lint.<point>` line for each of the 13 `lint.lint*` points that a cold, uncached run crosses.  [changed: RECHECK-SHARED 29 Nov: the one METER row format is `METER\t<point>\t<crate>\t<tool>\t..` (profiling.md 1.4): a `METER\tlint.lint.<point>\tryo_lint\tclock` line]

## Not checked
- UNRESOLVED (needs the owner): `no-local-timing` against build 139's run counters. Lint must keep printing `CHECK_SESSION live prep= admission= assembly=` (benchmarks decision 8, full.py's seven-stage assertion, read from the gate images). Build 139 times them with local clocks:  [superseded: RECHECK-SHARED 29 Nov: answered by O8 (profiling.md section 7): the run counters are the kit's RunCounters slot, composed in `ryo_scheduler::GateKit` by every product and gate image; `no-local-timing` holds with no exception]
  - `thread_cpu()` at crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:552-554, :728 and :818;
  - the admission workers' CPU from `jobs::run` at :614-624;
  - `crates/ryo/crates/executor/src/check_session/replay/batch.rs:221-223` for `prep`.
  The gate images compose `AllOff`, so the kit cannot feed these counters without breaking G4 and the +0.2% gate. My pick: `no-local-timing` names the build-139 run counters (benchmarks decision 8 list) in its rule text, and they stay as build 139 has them (as execute's `ScanClocks`, M18). The other way is to retire those keys from the gate images and read them from the metered images.
- Whether the SDK's and the command line's marker types will carry `type Instruments` the way I wrote them. Beads .20 and .21 do the same, but they had not been reconciled with execute's `ScanEnv` and project's `CrossFileEnv` beads when this was written.
- `lint.lint.read` assumes the per-file corpus read happens in lint's job, as sheet 5b step 6 says. At the tip it happens inside execute's visit (crates/ryo/crates/executor/src/check_session.rs:996).
- I did not check line-by-line that no other private concept in lint is a `<Concept>Service`. I used sheet 5t's list: admit, route, decode.
