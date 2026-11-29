# application/execute
STATUS: drafted (28 Nov 2026; reviewed in review.md, not agreed). Bead ryo-fmx3.1.13.23.4.11. Every line naming a `ryo_table` type is UNPROVEN until `domain/table/spike.md` records a pass.
Revised after review.md (28 Nov): `StepCount` is imported from plan, the per-file refusal is renamed `FileRefusal`, `Bytes` is the language's, the symbols types take their revised names (`Dictionary`), main's digest, observer and run-decision traits get fates, and the aim-3 list and the B10 decision are added.
Adversarial review (28 Nov): `open` becomes once per worker for every language, rules carry `every_row`, answers carry their place, carried inputs are keyed by programs' `CrossingOutput`, paths and typed failures come in, and the store held inside operators' `FileBuffers`, the per-file run counts and the input-to-relation map are listed as blocking on other sheets (adversarial-review.md; changed lines carry [ADV]).
System review (28 Nov): `Prepared` is renamed `ScanInputs`; one scan serves every request listing a file (`EnabledRule.request`, per-request `hosted`); the phase clocks the benchmarks read are `ScanCounters.clocks` under `bench-hooks`; the fill sink is the store's writer, so the per-cell copy is gone; B1/B4/B5/B9 are met by operators (`FileBuffers::store`, `counts`), programs (`Programs::input`) and table (`implied_of`, `own_end`) lines.
Made 28 Nov (owner: make it now; bead ryo-fmx3.1.13.23.4.105): the tree is `domain/tree`, so the scratch's reused tree is `ryo_tree::FileTree` and this crate imports `tree` in place of `store` (section 9).
Re-reviewed 29 Nov against REVIEW-CHECKLIST.md (bead ryo-fmx3.1.13.23.4.150; review.md beside this sheet): C2 (no method hands out the worker's store: section 5r), H1 (Owns), F1/F4 (section 7, the brief's PERF TO HOLD), J3 (summary), I1/I4 (DONE WHEN), M18 (`cpu-time` in every build); lines tagged `[changed: REVIEW 29 Nov: <check>: ..]`.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). B133 = f0219b3b3 (cited only where the
thing existed there and on neither side). Read with `git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`; no checkout.
X = `crates/ryo/crates/executor/src`. The drafted listing is `api.txt` beside this file.

SIMPLER 29 Nov: `Instruments` has no clock read (`enter`, `leave`, `outcome` only), so this crate reads no thread CPU: build 139's clock keys it fed (`ScanClocks`, `child_cpu`/`worker_cpu`, `workers_cpu`, the `CHECK_SESSION` clock keys) are `ryo_profile::outbound::instruments::adapters::run_counters::adapter::InstrumentsRunCountersAdapter`' readings at this crate's points, printed by that adapter as one `CHECK_SESSION clocks` line under build 139's names; the fields that carried them are removed from api.txt. [changed: SIMPLER 29 Nov: owner "simplify it"]

FLAGS 29 Nov: F2: execute calls screen's `contents` before the fill and `checks` after it (no `ScreenPass`). F3: the `ryo::node_counters` event is lint's report adapter's. [changed: FLAGS 29 Nov: F2] [changed: FLAGS 29 Nov: F3]

## 1. Owns

One file's scan: its prepared programs run over that file, its answers handed up once. [changed: REVIEW 29 Nov: H1: one thing without "and"; was "Running a request's prepared programs over one file, and handing that file's answers up once."]

One thing. "Run" and "hand up" are the two ends of the same per-file call, not two concepts: the answers exist only while the
file is lent (its tree, words and fact sources die when the language's callback returns), so whoever runs the file must also
locate and hand up its rows. What this crate does NOT own, though the tip's `visit` does all of it today: preparing and binding
programs (domain/programs), deciding which programs can answer in a file (application/screen, called from here), what each
operator means (domain/operators, called from here), spreading files over workers (inbound/lint and outbound/scheduler),
reading bytes and file metadata (outbound/corpus), the kept store (outbound/cache), and the cross-file phase
(application/project, which reads what this crate hands up and lends back what a file needs of the project).

## 2. On main (f4ae3bd802)

**Where.** The concept is spread over three crates, one call deep each:
- `core/src/application/file_analysis` (2,716 lines without tests, 3,315 test lines; 49 files): the per-worker visit of one
  file: read it, gate the rules, parse it, call the engine, decode what it answered.
- `execution/src/inbound/use_cases/execution` (187 lines without tests; 9,547 test and fixture lines in 80 files): the use
  case that begins a request's execution, and 75 `pub use` re-exports that make up its vocabulary (`interface.rs:5-79`).
- `execution_runtime/src/application/file_dag`: `program/request_execution` (260 lines), `program/file_session` (199),
  `fact_lookup` (220) and `file_pass` (2,099): the one per-file route, `run_file`.
- Total for the concept, without tests: about 5,681 lines (2,716 + 187 + 260 + 199 + 220 + 2,099).

**Its contract, word for word.** The use case that begins a request:
```
pub trait ExecutionUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:82
fn execution(  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:85
pub enum Observing<O: ?Sized> {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:95
pub struct ExecutionUseCaseImpl;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:11
pub const fn new() -> Self {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:16
```
`execution(&self, program: &PreparedExecutionProgram, corpus: &[CorpusInput], observer: Observing<dyn ObserverPort>) ->
RequestExecution` (`interface.rs:85-90`). The handle it returns runs one file per call:
```
pub trait ProgramRequestExecutionPort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:18
fn observations<'a>(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:25
fn finish(self)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:31
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:37
fn project_phase(&self) -> Result<ProjectPhase<'_>, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:49
pub fn begin(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:123
```
`run_file(&self, input: FileRunInput<'_>, symbols: &mut Symbols, capture: CaptureContext<'_>, facts: &mut dyn FactsWorker) ->
FileRules` (`interface.rs:37-43`): one call per file, every rule of the file in rule order, answers back as one value. That is
the shape this draft keeps. Its types:
```
pub struct CaptureContext<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:42
pub struct FileRunInput<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:53
pub enum FileStop {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:102
pub enum RuleAfter {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:112
pub struct RanRule {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:133
pub enum FileEnd {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:143
pub struct FileRules {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:153
pub struct Partial {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/coverage/types.rs:25
```
What `run_file` is handed for the worker's rows (main's per-worker store, the thing `Tables` replaces):
```
pub trait FactsWorker: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:34
```
And the per-file driver in core, public only through its constructor:
```
pub struct FileAnalysis {  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:46
pub fn new(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:101
pub(crate) fn visit_file(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:117
```
`FileAnalysis::new(corpus: Arc<dyn CorpusPort>, language: Arc<dyn LanguagePort>, digest: Arc<dyn DigestPort>, memory: Arc<dyn
MemoryPort>)` (`service.rs:101-106`).

**Public items, counted by reading the files above:** 29. `execution`: 5 (`ExecutionUseCase`, its method, `Observing`,
`ExecutionUseCaseImpl`, `new`) plus 75 re-exports; `execution_runtime`: 22 (`ProgramRequestExecutionPort` and its 4 methods,
`RequestExecution`, `ObservationArenas`, `begin`, and the 14 types of `file_session/types.rs`: `SourceLanguage`,
`SemanticSupport`, `KindSupport`, `FinishedReadiness`, `CaptureContext`, `FileRunInput`, `Partiality`, `FileStop`, `RuleAfter`,
`EmittedRoot`, `RanRule`, `FileEnd`, `FileRules`, `FrontierCaptures`); `core`: 2 (`FileAnalysis`, `new`). `FactsWorker` (1
trait, 5 methods) is counted with the store, not here.

**Who implements it.** `impl ProgramRequestExecutionPort for RequestExecution` and `impl ExecutionUseCase for
ExecutionUseCaseImpl`, one each:
```
impl ProgramRequestExecutionPort for RequestExecution {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:17
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:43
```

**Who calls it.** Product: one call site, core's evaluation step, reached per job from core's streaming:
```
let ran = visit.setting.services.run_file(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/evaluation/service.rs:112
.visit_file(worker, course.visit, course.files, job);  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/streaming/service.rs:181
```
`FileAnalysis::new` is called by the command line (`cli/src/resources/query/run/composition.rs:69`), core's lint acceptance
(`core/src/inbound/use_cases/lint/acceptance.rs:104`), two command-line test fixtures (`cli/tests/fixtures/replay/{base,
counting}.rs`), one core fixture and four core tests. Tests: `run_file` appears on 106 non-comment lines under
`execution/tests` and `execution/src/inbound/use_cases/execution/fixtures*` (by `git grep -n run_file`; one helper per suite
wraps it).

**Proof.**
- `execution/tests/boundary_contract`: 162 files, 149 `#[test]`, in 15 groups (`combined`, `compiled_rules`, `completion`,
  `file_intents`, `file_run`, `mode_order`, `preflight`, `project_phase`, `publication`, `refusal_order`, `resources`,
  `scheduler`, `shared_walk`, `submission`, `union_rows`), almost all through `run_file`.
- `execution/src/inbound/use_cases/execution`: 54 `#[test]` and one acceptance scenario ("An empty request begins and
  finishes").
- `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}`: 4 `#[test]` over case tables (19
  labelled cases in `demand` and `lifetimes`); `program/{preparation, request_identity}`: 3.
- `core/src/application/file_analysis`: 13 `#[test]` (`service_test.rs` and `service_test/{capture, failure, gating, manifest,
  recovery, replay, resident, visit}`, `language_source/service_test.rs`).
- One divan bench on the store the call is handed: `execution_runtime/benches/performance/facts/bench.rs` ("the facts hex's
  adapters back to back").

**Tastemaker entries on it** (`crates/ryo/tastemaker.toml` at f4ae3bd802): line 9 (`file_dag` is its own workspace member);
lines 18-19 (what `execution_runtime` may depend on); line 65 (`derived-view-acquisition`, owner concept `application/file_dag/derived`); line 68
(`runtime-authority`); line 69 (`program-implementation-boundary`); line 72 (`operator-meaning-once`); lines 73-74
(`fact-reads-through-lookup` on `file_pass/**` and `fact_lookup/**`: the per-file pass reads facts only through its lookup);
line 75 (`driver-implementers`); line 76 (`entry-traits-witnessed`, naming `execution/interface.rs` and `request_execution/interface.rs` among seven interfaces); lines 198-201 (`nu-hex` and
`crate` for `execution_runtime` and `execution`). These long lines are cited by number only.

## 3. On the perf branch (2a207464c)

**Where.** No crate. The concept is the proof-of-concept `executor`, in about 4,700 lines across 19 files:
`X/check_session.rs:540-1654` (1,115 lines: `Bindings`, `Bound`, `bind`, `Version`, `versions`, `ReaderState`, `HeldFile`,
`visit`) and `:146-180` (`Clock`); `X/check_session/{worker.rs 238, jobs.rs 23, file_programs.rs 134, named.rs 119,
completeness.rs 86, report_slots.rs 167, refusal.rs 140, shared.rs 84}`; `X/finish/{session.rs 671, answer.rs 356,
answer/report.rs 69, frame.rs 70, known.rs 293, emptyprop.rs 297, fill_len.rs 34, lazy_view.rs 47}`; `X/reader_run/packet.rs`
(689); `X/host_columns.rs` (37). (Line counts include a few inline test modules.)

**The interface actually called.** One function of 17 parameters and 790 lines, entered once per worker shard and looping over
files inside:
```
pub fn visit<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:864
pub struct ReaderState {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:844
pub struct HeldFile {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:851
pub struct Clock {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:146
pub struct Source {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:180
```
What one `visit` does, by line range (read at the tip):
- once per shard (`:883-990`): interns the reader's words into the worker's `Run`, merges the screens, then for every binding
  calls `host(binding, &mut run)`, the requirement cache, `BoundRequirements::bind` (interning through `run.sym`), `bind`, and
  `merged.add`; then one shared plan and one evaluator for the shard:
```
let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
let mut exec = Exec::new(&plan);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
pub struct Bindings<'p> { index: Vec<usize>, entries: Vec<Result<Bound<'p>>> }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:550
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
pub fn finish(mut self) -> (Rc<Plan>, rustc_hash::FxHashMap<String, Rc<Table>>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:75
```
- per path group (`:996-1006`): reads the bytes itself, with `std::fs::read`, one read per inode and content:
```
pub fn versions<'s>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:726
pub struct Version<'s> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:707
pub struct ReadFailed {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:718
```
- per file version (`:1009-1645`): computes the file's demand, builds the parse request, opens the language's numbered reader
  once per worker and asks it to lend the file; everything else runs inside the language's callback, because the tree lives
  only there:
```
let mut consume = |loan: Option<(l::NumberedFile<'_>, &mut l::Symbols)>| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1095
let reader = numbered_reader.get_or_insert_with(|| supplier.open());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1618
reader.visit(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621
assert!(!called, "a file version was supplied twice");  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1628
```
  Inside: the content screen (`:1175`), fill of the facts the surviving programs read (`:1223`, `packet.index` `:1275`), the
  bound-proof screen (`:1286`) which may answer a rule outright (`:1305`), named tables (`:1321-1361`), the line-count host
  table (`:1375-1390`), project-layout tables (`:1392-1430`), then per active rule either a closed contribution into the
  cross-file `World` or a file-only evaluation:
```
&& contents.excludes(b.test, &b.requirements, |out| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175
let filled = packet.fill_numbered(supplier, &missing, fact_words.as_deref_mut().expect("file word dictionary"));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1223
screen.exclude(&positions, &mut active, &mut bound, &mut run, tree, provider.projects_words.then_some(provider.text.as_slice()), &distinct, &held.literals, patterns, &mut held.proof_atoms,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1286
let version = version.get_or_init(|| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1544
let make_frame = || finish::session::frame(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1547
let value = shared.as_mut().expect("project output was bound").contribute(b, &mut exec, current, &mut run, id.0, &mut facts_view, cut,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1563
let value = finish::session::pair(&mut exec, current, &mut run, &mut facts_view, b.plan, binding, &b.slots, &local_coverage);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1590
world.insert_empty(slot, &source.path, b, &mut run, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1526
pub fn frame<'a, 't>(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:398
pub fn pair(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:412
pub fn covered_empty(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:447
pub fn reachable_partials(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:457
pub fn publish_locations(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:546
```
- answers go into slots, per (request, file) pair, located with the lent tree:
```
pub fn set(&mut self, slot: usize, answer: Answer) {  @2a207464c:crates/ryo/crates/executor/src/check_session/report_slots.rs:67
pub fn locate(&mut self, path: &str, tree: Option<&crate::languages::NodeTable>, bytes: &[u8], coordinates: &mut crate::languages::contract::FindingCoordinates) -> Result<(), crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:199
pub struct Reported {  @2a207464c:crates/ryo/crates/executor/src/finish/answer/report.rs:6
pub struct Row {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:101
pub struct Words {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:18
```
- failures, per slot, as one enum that mixes load-time and run-time causes:
```
pub enum Refusal {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:7
pub enum ProviderFault {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:77
answers.set(slot, Err("a relation filled on first use was not a complete answer".into()));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1607
|| "provider did not deliver exactly one numbered file".to_owned(), |e| e.to_string());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1642
```
- fill on first use: the file's lazy fact reader is the executor's own `Provider` implementation:
```
pub struct Lazy<'a, 'd> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:35
pub struct Packet {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:153
impl finish::Provider for View<'_, '_, '_> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:471
```
- I/O inside the engine, besides `versions`: the executable bit is a `std::fs::metadata` per file:
```
pub fn executable(path: &Path) -> std::io::Result<bool> {  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:14
let path = format!("{}/{}", run.root_dir, run.paths[file]);  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:28
```

**Callers.** One chain: the SDK's `execute_round` -> `Batch::epoch_with_store` / `epoch` -> `read_pending` -> `dispatch` ->
`visit` (twice in `dispatch`: inline for one shard, through `jobs::run` for many):
```
pub(crate) fn execute_round(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:37
self.batch.epoch_with_store(&self.languages, &mut self.state, Some(store));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:392
pub fn epoch_with_store<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:475
pub fn read_pending<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:561
session::worker::dispatch(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:604
pub fn dispatch<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:55
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:85
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:149
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
world.receive(transfers, sources);  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:236
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
```
Files per crate that reach the concept: executor 3 (`replay/batch.rs`, `worker.rs`, `replay.rs:225` for the command line's
replay), sdk 1 (`session/entry.rs`). The SDK also reads the shard's counters to emit the event the benchmarks read:
```
tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405
```

**Public items:** about 205 `pub` item declarations in the 19 files (192 in the 18 helper files by
`grep -c -E '^\s*pub (struct|enum|trait|type|fn|const|static|mod|use) '`, 12 in `check_session.rs:540-1654`, `Clock` with 27
public fields). Every one is public only because the executor is one crate with no internal seams.

**Proof.** 13 `#[test]` touch the concept: `refusal_test.rs` 5 (provider faults), `reader_run/packet.rs` 4 (the file's fill),
`finish/session.rs` 2, `finish/answer.rs` 1 (`closed_span_after_an_unlocated_node_places_the_finding`), `file_programs.rs` 1.
No test calls `visit` or `dispatch`; the per-file route is proved only end to end, by the twelve workloads of
`build/ports/short-check.sh` (evidence repository) and the SDK's tests. No acceptance scenario.

**Tastemaker entries** (`crates/ryo/tastemaker.toml` at 2a207464c): line 105 (`crate-executor`, the executor "keeps its own,
narrower lint table"); lines 31-32 (what `executor` may depend on); no `nu-hex-executor` entry. Line 71
(`entry-traits-witnessed`) still names `crates/execution/src/inbound/use_cases/execution/interface.rs` and
`crates/execution/tests/boundary_contract/submission/witness/fixtures.rs`, which do not exist at the tip (`git ls-tree` of
`crates/ryo/crates/execution/src` lists only `metadata` under `inbound/use_cases`): a stale entry.

## 4. What changed between them

- **Removed:** main's whole route. `execution_runtime` (`file_dag`, the facts, observer and operators ports) and `execution`'s
  use case went in `861c7de10e` (26 Nov, "the old executor goes"); core's engine arms in `ff4533b99a` (26 Nov); build 133's
  `engine` crate with `ScanUseCase` in `fc94354b0c` (26 Nov). With them went 149 boundary-contract tests, 54 use-case tests, 13
  file-analysis tests, 7 file-pass and program tests, the facts bench, and 133's 22 scan scenarios (section 6).
- **Added:** the executor's per-shard driver. It arrived by rename (`f2869d1f74`, 26 Nov, "move the vector executor to
  crates/ryo/crates/executor/src") from benchmark code; 34 commits touch `check_session.rs` since, and `git log --follow`
  counts 166 on it in all, so most of the gains it carries were made before the rename, under `crates/ryo/crates/engine/benches/vec`.
- **Changed, and measured:** one shared plan per reader with step results reused per file version (`5aee5787c1`, 24 Nov;
  64.064 -> 52.952 CPU-s); reader state released at delivery, the keep switch and parse cache removed (`887a8531e7`, 25 Nov;
  engine CPU 19.00 -> 16.61 s); fill on first use (`4b6cf1c93b`, 25 Nov); typed packed answers (`a28abaab18`, 24 Nov; peak
  1,845 -> 1,510 MiB); the pack lowered once per request (`28017029a9`, 25 Nov). And the loss: joining three drivers on 25 Nov
  with the most general as base (perf-gains row 6: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms).
- **Lost that should not have been:**
  1. A per-file contract. Main had `run_file`, 133 had `scan`; the tip has none, so the screen, the fill, the cross-file
     hand-off, the store and the corpus are all reached from inside one function (`visit` takes `World`, `Run`, slots, and
     calls `std::fs`).
  2. Its proof: 149 + 54 + 13 + 7 tests and 22 scenarios (section 6) against 13 today.
  3. A frozen prepared set: 133's `EnginePort::state_for(&Programs)` built a worker's scratch from shared programs; the tip
     binds every program again in every shard (`:952-986`). Measured cost in perf-gains row 13: prep 1.637 s against 0.351 s.
  4. I/O out of the engine: main read bytes through `CorpusPort` (in `FileAnalysis`); the tip reads them in `versions` and
     stats files in `host_columns`.

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

[OWNER 28 Nov] The listing has 53 lines: 36 public items, 16 enum variants and 1 impl line (1 `[133]`, 6 `[perf]`, 26 `[changed]`, 20 `[new]`; 44 before the owner's no-Option change, 42 before the adversarial review, 43 before the revision moved `StepCount` to plan). Against
29 public items on main (plus 75 re-exports) and about 205 on the tip. Three sheets drafted beside this one were read and
their names used: domain/programs (`Programs`, `LanguageNumber`, operators' `RuleOrdinal` as the rule's key),
application/screen (`ScreenUseCase`, `Screens`, `ScreenFile`) and application/project (which implements this
crate's `CrossFileSink` and `ProjectTables`; it took one `ryo_execute::Carried<S>` per file before the owner's
no-Option change, section 5o).

### 5a. The claim it starts from, checked

Appendix A 3.9 drafts `ScanUseCase::scan<S: TablePort>(&self, programs: &Programs, enabled: &EnabledRules, file:
FileFacts<'_>, scratch: &mut ScanScratch<S>, out: &mut FileAnswers<S>) -> Result<ScanCounters, ScanError>` and `FileAnswers<S>
{ rows, carried, notices }`, "handed in: ScreenUseCase, operators' RunUseCase, a TablePort" (the appendix's names; `Run`, `Tables` since DOMAIN 28 Nov). Checked against the code:
- **Right:** one crossing per file; answers as one value per file, not 133's per-row callback; generic over the store; the
  screen and the run handed in. 133's names are real:
```
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
fn scan(  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:32
pub trait FoundRows {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:30
pub struct ScanScratch(pub(crate) ScratchEngine);  @f0219b3b3:crates/ryo/crates/engine/src/domain/scratch/types.rs:41
fn state_for(&self, programs: &Programs) -> ScanScratch;  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:56
```
- **Wrong, 1: `FileFacts` is not what a language hands the engine at the tip.** It exists and the nine languages' `walk`
  contracts still fill it, but the language crate adapts every walk into the numbered visit before the engine sees it
  (`walk/numbered.rs:1`, below), and the executor never names `ryo_language`'s `FileFacts` (its own `fact_view::FileFacts`
  is a different trait of the same name, `finish/fact_view.rs:172`). The live hand-off is the numbered lend: the engine opens
  the language's reader once per worker and the language calls back once per file with a `NumberedFile` that lives only for
  that callback:
```
pub struct FileFacts<'f> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:35
//! The one adapter from a language's walk to the numbered visit the one-path driver consumes: every language that implements  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:1
pub trait FileFacts {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:172
pub struct NumberedFile<'a> {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:53
pub trait NumberedVisit: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:139
fn open(&self) -> Box<dyn NumberedReader + '_>;  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:151
fn visit(&mut self, request: super::types::ParseRequest<'_>,  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:161
```
  So `scan` cannot take an already-lent file without inverting the language's loop. The draft has `scan` take the file's
  identity and bytes and do the lend itself (decision 1).
- **Wrong, 2: `programs` per file.** The programs, screens and language are the same for every file of a worker; passing them
  per file is noise and invites per-file set-up. They go into `open`, once per worker (decision 2).
- **Wrong, 3: the cross-file hand-over was not placed.** `application` is ordered `screen < execute < project`, so execute
  cannot import a type of project. [OWNER 28 Nov] The draft declares the port `CrossFileSink<S>` here and project
  implements it (the first draft declared a value, `Carried<S>`, that project imported; section 5o).
- **Missing:** a way for project-level tables to reach a file (the tip's `Layout::slice` inside `visit`), the per-worker
  store's return, the dictionary answers are numbered in, and `notices`: 133's `WorkNotice` has no code on main or the tip,
  so it is not drafted.

### 5b. The calls: `open`, `scan`, `close`

133's trait name and bounds are kept; the three methods are drafted:
```
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
    fn open<'p, S: Tables>(&self, prepared: ScanInputs<'p>, store: S) -> ScanScratch<'p, S>;   @new
    fn scan<S: Tables, X: CrossFileSink<S>>(&self, file: ScanFile<'_, S>, scratch: &mut ScanScratch<'_, S>, out: &mut FileAnswers<S>, cross_file: &mut X) -> Result<ScanCounters, ScanError>;   @new
    fn close<S: Tables>(&self, scratch: ScanScratch<'_, S>) -> S;   @new
```
- [ADV] `open` is 133's `state_for` given the store it will make tables in. One worker calls it **once**, for every
  language of the load (a worker has one store: lint's `St` opens one per job, the store sheet's `Stores::worker` one per
  thread; a scratch per language would need a store each, a `FileBuffers` over the whole merged plan each and a dictionary
  layer each, whose ids above the frozen count would differ between one worker's scratches). It makes the operators'
  `FileBuffers::new(store)`, one `Dictionary` layer (`Programs::symbols().layer()`), one screen scratch, one reused
  `ryo_tree::FileTree` and the prepared shapes (`Tables::prepare`) of each rule's answer; each language's numbered
  reader is opened on its first file, as the tip does (`:1618`). It does **no** binding, merging or interning: the tip's
  `:952-990` is domain/programs' `load`, once per language (the programs sheet: "nothing of it runs per worker for a rule
  and a language"). The scratch is not `Send` (each language's `Box<dyn NumberedReader>`, the thread's store): it is
  opened, used and closed on one worker thread.
- `scan` is one file, start to end: work out what the enabled rules read (by `ScanFile.language`: `FileLanguage::Claimed(n)`
  calls `Programs::reads(rule, n)`, `Unclaimed` calls `Programs::reads_unclaimed(rule)`; OWNER 28 Nov no Option, reconcile:
  programs' `reads` took an `Option<LanguageNumber>`) and the screen's `Screens::asked_first`; ask the language to lend the file once; inside the lend call `ScreenUseCase::screen` with the file
  (this crate's `ScreenFile`); fill on first use; run each surviving rule's emitted root (`Programs::emit(rule).node`)
  through `Run::run` over one `FileBuffers`; turn an `Answered` verdict's located nodes into rows (the tip's
  `publish_locations`); read project-layout tables through the port; locate rows while the tree is lent; write `out`, and
  send what crosses to `cross_file` during the same lend ([OWNER 28 Nov], section 5o). The
  language's per-file `Symbols` are cleared per file as today (`:1617`).
- `close` gives the store back, so its tables are released into the pool of the worker that made them (perf row 37).

### 5c. What `open` and `scan` take

- [ADV] `ScanInputs<'p> { programs, languages, unclaimed, paths }`. `programs: &Programs` is domain/programs' frozen set
  (`Send + Sync`, perf row 13); `languages: &[ScanLanguage { connection, screens }]` holds every linked language in the
  load's order (`languages[n]` is `LanguageNumber` n, what `Programs::reads` is keyed by): its connection, the one shape of
  a linked language the language sheet settles (Appendix A 3.11), and application/screen's frozen screens for it (perf
  row 19); `unclaimed: &Screens` serves files no language claims (the tip's `reader_id = None`), made by screen's
  `ScreenUseCase::prepare_unclaimed(&programs)` (OWNER 28 Nov no Option, reconcile: was `prepare` with no language number); `paths[f]` is the path of
  the run's `FileId` f, which a kernel reads for a `File` cell through `Resources::path` (the tip's shared `run.paths`,
  read in `host_columns.rs:28`; `ScanFile.path` names only the file being scanned). They replace `visit`'s parameters
  `parser`, `reader_id`, `programs`, `program_of`, `contracts`, `cut_of` and its `state.screens`.
- `ScanFile<'f, S> { file, path, language, read, rules, hosted, named_language, observe, project_tables }`, per file, because one worker
  may scan files of several requests and languages ([ADV] `language`, the tip's `Source.reader`; [OWNER 28 Nov] a
  `FileLanguage`: `Claimed(LanguageNumber)` or `Unclaimed`, no longer `Option<LanguageNumber>`).
  `file: FileId` and `path: SourcePath` are the run's number and the path a rule reads;
  `read: Result<&FileVersion, &CorpusError>` is the corpus's file version (bytes, content key, stamp, and, a requirement this
  sheet puts on outbound/corpus, the executable permission) or why it could not be read (with "missing" told apart from
  "unreadable", the tip's `ReadFailed { reason, missing }`); a failed read is still scanned as a host-only file, as the tip
  does (`:761-769`). `rules: EnabledRules` are the prepared programs that apply to this file, each with whether it needs an
  accepted syntax tree (the tip's `FilePrograms` jobs without the answer slots, which are lint's, plus `Program.accepted_only`,
  which the programs sheet gives to execute) and [ADV] whether every emitted row is kept (`every_row`, the programs sheet
  gives it to execute too; without it `query run` loses rows that share a rule, subject and key):
```
pub every_row: bool,  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:44
if table.n == 1 || every_row { rows.push(row); } else { keep_finding(&mut seen, row); }  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:534
```
  `hosted: &[S::Table]` is the request's host tables in the load's declaration
  order, made once per worker and request through `ScanScratch::store` (the programs sheet: rows reach a kernel per file
  through `PlanInputs::hosted(HostedNumber)`; the tip numbers them per shard in the `host` closure, `batch.rs:623-637`).
  [changed: REVIEW 29 Nov: C2: `ScanFile.hosted` goes: `open` makes each request's host tables in the worker's store from `ScanInputs.hosted` (lint's `HostTables`, section 5r) and keeps them in the scratch; `PlanInputs::hosted` reads them by `EnabledRule.request`]
  `named_language` is the tip's `reader.explicit(source.reader.is_some())` (`:1620`). [OWNER 28 Nov] `observe: &dyn
  FileProject` is the root's repository view the language may consult while the file is lent (the tip's
  `source.environment`); always handed, never `Option`: the tip leaves it out only for a file whose language does not
  `uses_project` (`source.rs:66`), every request is given an authority, and no language reads it at the tip (all nine
  take it as `_`), so a language that reads no repository state simply never calls it.
  [OWNER 28 Nov] `project_tables: &dyn ProjectTables<S>` [changed: REVIEW 29 Nov: C2: `&dyn ProjectTables`, no store parameter] is the request's project population, lent per file
  (decision 3); always handed (project's `project_population` returns one for every request) and asked only for a rule
  whose `Programs::input` (or `input_unclaimed`) is `InputSource::Project`, the tip's `has_layout` and `bound.layout` test:
```
if has_layout {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1392
pub fn takes_environment<L: Source>(languages: &[L], reader: Option<&str>, path: &str) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/source.rs:66
repository: Some(authority.clone()),  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:691
```

### 5d. What `scan` hands up

`FileAnswers<S> { rules }`, one per file, reused across files (`clear`), and the `CrossFileSink` handed to `scan`:
- `rules: Vec<(RuleOrdinal, RuleAnswer<S>)>`: per enabled rule, `Rows { table, partial }` (one typed table in the worker's
  store, rows already located), `Empty { partial }` (no table made: most rule runs answer nothing) or `Refused(FileRefusal)`.
  `partial: Vec<PartialRead>` is the tip's per-answer "unknowns" (relations read in part that matter to the rule).
  [ADV] "Located" has a place in the type: the table's columns are the emit's (`PreparedProgram::shape(emit.node)`) followed
  by two `CellKind::Number` columns, the finding's line and column, the tip's `Row.place`; the first draft named no place
  for them. The table is written with `gather` over the emit node's rows and one `TableWrite::column` per place column,
  reading through column cursors (`TableRead::column`), never `cell` per cell (the table spike's lesson, spike.md F8/F9):
```
pub place: (u32, u32),  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:104
```
- [OWNER 28 Nov] `CrossFileSink<S> { rows, none, notes, manifest }` [changed: REVIEW 29 Nov: C2: `rows` takes the crossing packed, `S::Packed`, by this crate's `Tables::pack`]: what this file hands the cross-file phase, sent
  during the same lend, implemented by project's per-worker hand-over. `rows(file, crossing, table, partial)`, [ADV] once
  per distinct `CrossingOutput` of the file's cut rules (`Programs::crossings`), so equal crossings of several rules are
  sent once, as the tip's `registry.identify` does; only the columns the plan's cut says cross (`Programs::cut`).
  `none(file, crossing, partial)`: the file is proved to give that crossing no rows (the tip's `world.insert_empty`).
  `notes(file, bytes)`: the language's project notes, sent even when no rule runs on the file; `manifest(file, text)`:
  the file is a manifest (both the tip's `project::Contribution`, `project.rs:277`). A file with nothing crossing calls
  none of them. This replaces the first draft's `carried: Option<Carried<S>>` with `CarriedInput { rows: Option<..> }`
  and `FileNotes { manifest: Option<..> }` (section 5o).
```
let outputs = registry.identify(&projections, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:676
```
- `ScanScratch::store` and `ScanScratch::symbols` let the caller read, decode and release the answer tables before the next
  file [changed: REVIEW 29 Nov: C2: `store` goes; answers are `S::Answers` (M1), read without the store, their words through `symbols`]; answer `Symbol` cells are numbered in the worker's layer (symbols sheet), [ADV] one per worker and never cleared;
  what lint keeps of a finding goes into symbols decision 5's small kept dictionary, which is what replaces the tip's
  `Arc<RwLock<answer::Words>>`.

### 5e. The port and the failures

- `ProjectTables<S>::file_tables(file, notes, relations, store, out) -> Result<Vec<PartialRead>, FileRefusal>` [changed: REVIEW 29 Nov: C2: `ProjectTables::file_tables(file, notes, language, wanted, dictionary, fills)`: written through the store writers `scan` lends, section 5r]: the
  project relations a file's rules read, restricted to that file, read with the file's project notes (`notes: &Bytes`,
  the bytes the scan also sends to `CrossFileSink::notes`, empty when the language writes none, as the tip's
  `notes.unwrap_or(&none)`; OWNER 28 Nov no Option, reconcile), written into the worker's store, named by the catalog's
  `Relation`. It is the tip's `Layout::read_file` then `Layout::slice` (`project.rs:196`, `:159`), which `visit` reaches
  directly today (`:1392-1428`). Who implements it is decision 3.
```
pub fn slice(&self, run: &mut finish::Run, aliases: &[(l::Relation, String)], path: &str, file: l::FileId, read: Option<&FileRead>) -> Vec<(String, Rc<Table>)> {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:159
pub fn read_file<L: super::FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:196
```
- `FileRefusal { Operator(OperatorFault), Provider { relation, fault }, Relation { relation, cause }, IncompleteFill,
  InputWithheld { file }, OverBudget }` [changed: CONSIST 28 Nov: the last two are project's request R1, the cross-file
  refusals it answers through `RuleAnswer::Refused`: a withheld input (main `PhaseStop::Frontiers`, the tip's
  `Inputs::Withheld`) and an over-budget rule (main `CrossFileError::Budget`, project decision 5)]: one
  rule's failure in one file. The tip's `Refusal` minus `MissingParameter`, `UnknownKind`, `UnknownRelation` (decided when rules
  load: domain/programs) and minus `Other(String)` (typed here, or the operators' `OperatorFault`). `ProviderFault` is the tip's
  four variants verbatim. [ADV] `Relation.relation` is a `RelationName`: the refused relation is a named (declared) one,
  keyed by its schema's name, not a catalog `Relation`:
```
Err(error) => { named_errors.insert(schema.name, error.into()); }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1354
```
- [ADV] `ScanError { NotDelivered, Walk(WalkError), ProjectTables(FileRefusal) }`: what stops the whole file; every enabled
  rule of the file is then answered with it by the caller, as the tip does (`:1640-1644`, `:1416-1420`). The first draft's
  `NotLent { cause: PartialCause }` put the language's error and "not delivered" into a partial-read cause; they are typed.
  133's `ScanError` variants were one rule's faults; they are `FileRefusal` here.
```
pub enum ScanError {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/errors.rs:22
pub struct PartialCause(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:8
pub struct ReadInPart {  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:44
```
- `ScanCounters` (8 counts in two newtypes, this crate's `RuleCount` and plan's `StepCount`): the tip's per-file `Clock` counts without its
  timings (the caller times). `step_runs` and `nodes_made` are what lint sums into the `ryo::node_counters` event.
```
pub struct ScanCounters {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:172
```

### 5f. How it is built

`ScanUseCaseImpl::<Sc, R>::new(screen: Sc, run: R)`, generic over `Sc: ScreenUseCase` and `R: Run`, so neither hot call
goes through `dyn`. 133's took a pattern port, which the operators sheet removes:
```
pub struct ScanUseCaseImpl {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/use_case.rs:35
pub fn new(matcher: Arc<dyn PatternSemantics + Send + Sync>) -> Self {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/use_case.rs:61
```
The edge (lint's composition) builds it once; lint's worker job calls `open`, then `scan` per file, then `close`.
[ADV] `Run` is only `Sync`, so the impl line states `R: Run + Send` for `ScanUseCase: Send + Sync`; every
generic store is `S: Tables`, whose `Writer` carries `TableFill` (DOMAIN 28 Nov; was the bound `S: TablePort<Writer: TableFill>`),
because the fill hands the store's writer to the language's `FactSource::fill(.., &mut dyn TableFill)` (one `dyn` call per column).
Privately, the crate implements three ports for the open file over one per-file fill-on-first-use cache:
`ryo_operators::PlanInputs` (the file's lazy facts, the lent tree, carried and hosted rows), `ryo_operators::Resources` (the
worker's `Dictionary`, the file's bytes, batch rendering) and `ryo_screen::ScreenFile<S>` (decision 4). [ADV] The tip
fills through a `RefCell` around the language's supplier (`lazy.supplier.borrow_mut().fill_columns(..)`, `packet.rs:251`);
the screen's `&self` port can be served the same way, once per relation, never per cell. OWNER 28 Nov no Option
(reconcile): the port's `words`, `rows_known` and `any_word` answer screen's `PositionWords`, `RowsKnown` and `WordScan`
(were `Option<&[TextId]>`, `Option<bool>`, `Option<bool>`); this crate's private implementation answers the named case
where the tip's packet answered `None`. Operators' `run` cannot: it holds
`&mut FileBuffers<S>`, which owns the store, while the fill must write into that store (decision 8).

### 5g. What stops being public, and the counts

| Side | Public items in the concept | In the draft |
|---|---|---|
| main f4ae3bd802 | 29 (execution 5, execution_runtime 22, core 2) + 75 re-exports | all go; `run_file` -> `scan`, `begin` -> `open` |
| build 133 f0219b3b3 | `ScanUseCase`, `scan`, `FoundRows` (2 methods), `FoundTarget`, `FoundCells`, `ScanCounters`, `ScanScratch`, `ScanError`, `WorkNotice`, `EnginePort::{state_for, measuring_state_for, ledger, scan}` | 4 names carried (`ScanUseCase`, `ScanScratch`, `ScanCounters`, `ScanError`), all changed |
| tip 2a207464c | about 205 in 19 files | none public; listed in api.txt `# NO LONGER PUBLIC` |
| drafted | 36 items + 16 variants + 1 impl line (OWNER 28 Nov) | — |

### 5h. Revised after review.md (28 Nov)
- **`StepCount` (B3).** One concept, a number of steps, was defined twice: `ryo_operators::StepCount(pub usize)` (plan
  api.txt:68) and this crate's `StepCount(pub u64)`. The listing now imports `ryo_operators::StepCount` for
  `ScanCounters::{step_runs, nodes_made}` and defines none; the review fixes the width at `u64` (this crate's
  width, which lint sums across files), which plan's listing must take (section 11). So this crate
  now imports domain/plan (section 9).
- **`FileRefusal` (B3).** The first draft's `RuleRefusal` shared its name with programs' load-time `RuleRefusal`
  (programs api.txt:47), a different concept (a rule that cannot load against one that failed in one file). Renamed
  `FileRefusal`; its four variants and `ProviderFault` are unchanged.
- **`Bytes` (section B).** `CrossFileSink::notes` (was `FileNotes.notes`) names `ryo_language::Bytes`: the relations listing moved `Bytes` to the
  language (relations api.txt:584, language api.txt:132), and `ryo_relations::Bytes` is defined by no listing.
- **Ledger fates (section D).** `DigestPort` (row 79), `ObserverPort` (row 85) and core's `RunDecisions` (row 126) are
  given fates in api.txt `# NO LONGER PUBLIC`; dropping the observer's per-step counts is decision 7.

### 5i. [ADV] Revised after the adversarial review (28 Nov; adversarial-review.md)
- Applied here: `open` per worker for all languages (`ScanInputs.languages`, `ScanFile.language`, `ScanInputs.unclaimed`);
  `ScanInputs.paths`; `EnabledRule.every_row`; the place columns of `RuleAnswer::Rows`; crossings keyed by
  `CrossingOutput` (now `CrossFileSink::{rows, none}`'s argument); `FileRefusal::Relation` by `RelationName`; `ScanError::{NotDelivered, Walk}`; the impl's `Send`; the
  `TableFill` bound on the store's writer; store in IMPORTS (the language's visit writes into `&mut ryo_tree::FileTree`).
- Not applicable here, blocking on other sheets (adversarial-review.md "Needs other sheets"): operators' `FileBuffers`
  owns the store and lends it to nobody (`store`, `into_store`, and the fill inside `run`: decision 8); operators keeps
  the per-file run counts behind the `ryo-profile` binary, so `ScanCounters::{step_runs, nodes_made}` cannot be filled; [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
  programs exposes no map from operators' `RelationInput` to the language's relation, the named relation or the project
  relation, nor the project relations a rule reads (the tip's `Bound.layout`); the tree read `implied_of`/`own_end` that
  locating uses was on neither `TreeRead` nor the store's `FileTree` (since met: `domain/tree`, B9).

### 5s. System review (SYS 28 Nov)
- **Rename.** `Prepared<'p>` is `ScanInputs<'p>` (shared vocabulary B2); `Prepared` names only the table's prepared shape.
- **No copy after a fill (PM note, N7).** The sink `fill` writes into is the store's `WorkerWriter` (`S::Writer:
  TableFill`); each column is taken from the store's spare (`TableFill::take`) and adopted by `column`. Nothing in
  execute holds a column between the language and the store.
- **B1** met: `FileBuffers::store`/`into_store` (operators). **B4** met: `FileBuffers::counts` -> `RunCounts`, read
  before `ended()`, summed into `step_runs`/`nodes_made`. **B5** met: `Programs::input(RelationInput, LanguageNumber) ->
  InputSource` for a `Claimed` file and `Programs::input_unclaimed(RelationInput)` for an `Unclaimed` one (programs;
  OWNER 28 Nov no Option, reconcile). **B9** met: `implied_of`, `own_end` on `TreeRead` (`domain/tree`, Made 28 Nov).
- **One scan per file for every request (lint L5).** `EnabledRule.request: RequestPlace` indexes `ScanFile.hosted:
  &[&[S::Table]]`, so a file listed by several requests with different host rows is scanned once. `observe` and
  `project_tables` stay per file (a file's project is its root's; requests over one root share it). Open: two requests
  over different roots that list the same file scan it twice, as today.
- **Split borrow (project V3, found again tracing the ten-worker path).** `ScanScratch::parts(&mut self) -> (&mut S,
  &Dictionary)`: decoding answers and `receive` need the store and the worker's layer at once. [changed: REVIEW 29 Nov: C2: `parts` goes: decoding needs only `symbols` (answers are `S::Answers`), and `receive` takes blocks this crate packed]
- **Phase clocks (benchmarks A1).** `ScanCounters.clocks: ScanClocks { read_parse, screen, evaluate }`, thread CPU
  seconds per file, filled only under `bench-hooks`. [changed: RECHECK 29 Nov: N48 (M18, O8): filled in every build, the clock read only through the kit's RunCounters slot (`run_counters().thread_cpu()`), which the gate kit makes real; no `bench-hooks` feature, no `cpu-time` dependency] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and every gate image compose `AllOff`, so these RunCounters reads answer `ThreadCpu(0.0)` and the clock keys print 0 there; their readings come from the measuring images (`*_metered` with `RYO_INSTRUMENTS=run_counters`), where the per-phase comparison with build 139 runs (profiling.md 1.7)]
- **Send.** Nothing here crosses a thread: `ScanScratch` and `FileAnswers<S>` live on the job's thread. Lint packs each
  `RuleAnswer::Rows` table with `Tables::pack` before it leaves the job (row 18); project's `receive` packs the
  crossing rows its `FileHandover` (the `CrossFileSink` lint hands `scan`) took [changed: REVIEW 29 Nov: C2: `scan` packs them before `rows`]. `ProjectTables<S>: Sync` holds because project's population is store-independent plain data (the tip's
  `Layout` parts; `impl<S> ProjectTables<S> for ProjectPopulation`), written into the worker's own store per file.

### 5o. No Option (OWNER 28 Nov)
Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a
configuration ocnern like that" / "optional is moronic". Every `Option` in the public lines is gone:
- `FileAnswers.carried: Option<Carried<S>>`, `CarriedInput.rows: Option<S::Table>` and `FileNotes.manifest:
  Option<ManifestText>` become the port `CrossFileSink<S>` with one method per case (`rows`, `none`, `notes`,
  `manifest`); `Carried`, `CarriedInput` and `FileNotes` are gone (section 5d).
- `ScanFile.language: Option<LanguageNumber>` becomes `FileLanguage { Claimed(LanguageNumber), Unclaimed }`.
- `ScanFile.observe: Option<&dyn FileProject>` and `ScanFile.project_tables: Option<&dyn ProjectTables<S>>` are
  always handed and called only when needed (section 5c).
- `ProjectTables::file_tables` takes `notes: &Bytes` in place of `&FileNotes` (the type is gone). Applied 28 Nov
  (reconcile): the tip reads a project relation in the visit with the file's own notes (`layout.read_file(..,
  notes.unwrap_or(&none))`, `check_session.rs:1403`); the scan hands the same bytes it sends to `CrossFileSink::notes`,
  empty when the language writes none, so project's population reads them without an `Option` and without a second
  path through `FileHandover` (which is `&mut` in the same scan).
Lines changed carry `[changed: OWNER 28 Nov no Option: was ..]` or `[new: OWNER 28 Nov ..]` in api.txt.

### 5u. Domain pattern (DOMAIN 28 Nov, bead ryo-fmx3.1.13.23.4.107 phase C)
- **Renames followed** (domain-interfaces.md section 0): `S: TablePort<Writer: TableFill>` -> `S: Tables` (its `Writer` carries
  `TableFill`), `TablePort::{prepare, pack, read}` -> `Tables::..`, `R: RunUseCase` -> `R: Run`. No signature changes shape; the
  impl and `new` lines and every `S`-generic type carry `[changed: DOMAIN 28 Nov ..]`.
- **nu-hex 0.4.0** (PM 28 Nov, tm-entries.md 5b): `src/domain/scanning/` is a concept. Its interface `Scanning` (crate-internal,
  not on the listing) is what `ScanUseCaseImpl::scan` asks per file: `reads` (what the enabled rules read: `Programs::reads` or
  `reads_unclaimed`, and `Screens::asked_first`), `answer` (one surviving rule's emitted root through `R: Run` over the scratch's
  `FileBuffers`, inputs filled on first use), `publish` (an `Answered` verdict's located nodes into rows, the tip's
  `publish_locations`). `ScanningService` is stateless; the use case calls it statically. Values move out of `types/`:
  `scanning/{scan_scratch,file_answers,file_inputs}/value.rs`. Five tests: callers = the one use case; crossed once per file
  (a rule's `answer` once per emitted root); fixture = the real service over a fake `Run`; second backend = a scan that
  answers a whole batch of files per call; no `Option`, no bare primitive (the TM pass's words).

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-execute`, `nu-hex-execute`, `idiomatic-rust`; tm-entries.md):
rows V1, V15, V31, V56, V57, V77 FIXED; V42 is owner decision 7.

- **One use case, one method** (`use-case-methods`, V31): `ScanUseCase::scan`. `open` and `close` needed nothing the use case holds
  (the readers come from `ScanInputs`, the buffers and tables from the worker's store), so they are calls of the scratch itself:
  `ScanScratch::open(ScanInputs<'p>, S) -> ScanScratch<'p, S>` and `ScanScratch::close(self) -> S`; still once per worker.
- **Full paths** (`import-directions`, V15): `ryo_execute::inbound::use_cases::scan::interface::ScanUseCase`, `ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl`; the root re-exports types only.
- **`ProjectTables`, `CrossFileSink`** (were `ProjectTablesPort`, `CrossFilePort`, V56 and V57): project, a crate above, implements both,
  so neither can be a port of this crate (a port's adapter lives in its own crate); they are value traits in the scan use case's
  `types.rs`, handed in per file and per worker as before.
- **No bare bool or tuple** (V1): `EnabledRule { syntax: SyntaxGate, rows: RowKeeping, .. }`, `ScanFile.naming: ryo_language::LanguageNaming` (the language's word for the tip's `explicit` flag),
  `file_tables(.., &mut Vec<RelationTable<S>>)`, `FileAnswers.rules: Vec<RuleOutcome<S>>`, `ScanScratch::parts -> ScratchParts<'_, S>` [changed: REVIEW 29 Nov: C2: `RelationTable`, `parts` and `ScratchParts` go].
- **Behaviour values** (V77): `ScanScratch` (`open`, `close`, `store`, `symbols`, `parts`) and `FileAnswers` (`clear`). [changed: REVIEW 29 Nov: C2: `ScanScratch` now `close`, `symbols`]
- **Kept against `use-case-ports`** (V42, owner decision 7; settled 28 Nov as generic ports, per PATTERN.md rule 3, section 5j: now `ScanUseCaseImpl<E: ScanEnv>`): `ScanUseCaseImpl<Sc, R>` kept its two type parameters. The screen and
  the run are called per file and are generic over the store `S: Tables`, so neither trait is object safe and an `Arc<dyn ..Port>`
  would need a `dyn` per cell read; the table spike computes about +0.7% on dagster for that (domain/table/spike.md:112), and perf row 39
  (native reads as columns, django 16.29 -> 13.93 CPU-s) rests on static per-cell reads.

**Files (TM 28 Nov).**
- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors (no use case).
- `src/inbound/use_cases.rs`: `pub mod scan;`; `src/inbound/use_cases/scan.rs`.
- `src/inbound/use_cases/scan/interface.rs`: `ScanUseCase`. `scan/use_case.rs`: `ScanUseCaseImpl` (and its `new`). `scan/use_case_test.rs`.
- `src/inbound/use_cases/scan/types.rs`: `ProjectTables`, `CrossFileSink` (value traits), `ScanInputs`, `ScanLanguage`, `EnabledRule`, `EnabledRules`,
  `FileLanguage`, `RequestPlace`, `ScanFile`, `SyntaxGate`, `RowKeeping`, `RelationTable`, `ScanCounters`, `ScanClocks`, `RuleCount`,
  `ThreadSeconds`. `scan/errors.rs`: `ScanError`. `scan/fixtures/fake.rs`: fakes of `ProjectTables` and `CrossFileSink` for the tests.
  [changed: REVIEW 29 Nov: C2: `scan/types.rs` also holds `HostTables` (value trait) and no longer `RelationTable`; `scan/fixtures/fake.rs` adds a recording `HostTables`; `scan/fixtures/contract.rs` holds the `ProjectTables`, `CrossFileSink` and `HostTables` cases; `scanning/types.rs` no longer holds `ScratchParts`]
- `src/domain/scanning.rs` (mod lines), `scanning/interface.rs`: `Scanning` (nu-hex 0.4.0, DOMAIN 28 Nov: concept 0.2.0, PATTERN.md); `scanning/service.rs` (+ `service_test.rs`):
  `ScanningService` and `impl Scanning for ScanningService`, plus the impls of `ryo_operators::PlanInputs`, `ryo_operators::Resources`
  and `ryo_screen::ScreenFile` for the per-file fill-on-first-use value `FileInputs` (crate-private); `scanning/types.rs`: `RuleAnswer`,
  `RuleOutcome`, `PartialRead`, `PartialCause`, `ProviderFault`, `ScratchParts`; values `scanning/scan_scratch.rs` + `scan_scratch/value.rs`
  + `scan_scratch/value_test.rs` (`ScanScratch`), the same for `file_answers` (`FileAnswers`) and `file_inputs` (`FileInputs`);
  `scanning/errors.rs`: `FileRefusal`.
- [changed: PICKS 29 Nov (owner: "sure whatever those look fine"; PENDING.md pick 2: oversized moved files split into crate-private concepts; review.md D4 "Not fixed", now fixed)] Five crate-private concepts, each
  `src/domain/<concept>.rs` (mod lines) + `<concept>/interface.rs` (one `pub(crate)` trait named for the directory) + `<concept>/service.rs`
  (its `<Dir>Service`, the build 139 code moved as it is) + `service_test.rs`, so no moved file is over the file-length rule:
  `screening_pass/` (`ScreeningPass`: check_session.rs 1009-1178 and 1184-1368, the screen passes and the fill between them, M15;
  `scan/use_case.rs` keeps 1369-1645); `carrying/` (`Carrying`: session.rs 573-626, frontier.rs 10-185, certificate.rs);
  `crossing_origins/` (`CrossingOrigins`: demand.rs 408-540, contribution.rs 321-414); `completeness/` (`Completeness`:
  completeness.rs, coverage/service.rs, trust/service.rs, session.rs 302-397, and the value `src/domain/completeness/relation_read.rs` +
  `src/domain/completeness/relation_read/value.rs` + `src/domain/completeness/relation_read/value_test.rs`); `file_relations/` (`FileRelations`: named.rs 61-119, refusal.rs 102-140, finish/host.rs,
  session.rs 398-472). `scanning/service.rs` keeps the publishing (session.rs 285-301, 473-572; answer.rs 59-100, 199-231, 261-267)
  and calls the five. The value `file_inputs` splits in two: `scanning/file_inputs/value.rs` (packet.rs 1-156, 158-225, the fill on
  first use) and `scanning/file_columns.rs` + `scanning/file_columns/value.rs` (packet.rs 241-595, reader.rs, host_columns.rs).
- [changed: PICKS 29 Nov: pick 6 (store 13.8): the word map is the store's one call] The file's word map: `file_inputs/value.rs` builds one `ryo_table::WordMap` per file from packet.rs:104-120
  (`WordMap::new(base run numbers, base count)` then `own` per file word, through `Dictionary::base`, `FrozenDictionary::same` and the run
  dictionary's `Intern::intern`; it keeps `base_word_sym` and the previous base, the tip's `fact_word_base`) and opens the language fill's writer
  with `FileBuffers::write_filled(&prepared, rows, &map)`; the store translates. One owner of the per-file translation: the store; one maker of the map: execute.

### 5j. Injection (DI 28 Nov, bead ryo-fmx3.1.13.23.4.114; PATTERN.md rule 3)
Owner, 28 Nov: dependency injection "makes testing so much easier"; the store must be swappable without contract changes. PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters (A), one environment trait once a service holds another crate's service or more than three (B), `dyn` only at a boundary crossed once per call or file (C); per-worker state (the worker's store, its dictionary layer) is made from an injected factory into the worker's scratch; a method takes only the entity; only edges name concrete types. Every changed api.txt line is tagged `[changed: DI 28 Nov: ..]` with its old text.

```
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    fn scan<X: CrossFileSink<Self::Store>>(&self, ScanFile<'_, Self::Store>, &mut ScanScratch<'_, Self::Store>,
                                           &mut FileAnswers<Self::Store>, &mut X) -> Result<ScanCounters, ScanError>;
}
pub trait ScanWorkers { type Store: Tables; fn open<'p>(&self, ScanInputs<'p>, WorkerShare) -> ScanScratch<'p, Self::Store>; }
pub trait ScanEnv: Send + Sync {
    type Stores: StoreFactory + Send; type Screen: ScreenUseCase; type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
}
impl<E: ScanEnv> ScanUseCaseImpl<E> { pub fn new(screen: E::Screen, run: E::Run, stores: E::Stores) -> Self; }
```
- **Form B.** The use case holds another crate's service (screen's) and the operators' run beside the factory, so its
  collaborators are one environment `E: ScanEnv` (`src/inbound/use_cases/scan/use_case.rs`, beside the struct). The edge
  names one marker type that implements it; a test names its own (`type Stores = RecordingStores`), as the DI
  prototype's `TestEnv` (7 lines plus 6, di-prototype.md section 3).
- **The factory opens the worker.** `ScanWorkers::open(&self, inputs, share)` (the use case's handle, a supertrait, so
  `ScanUseCase` keeps one method) makes the worker's store (`E::Stores::worker(share)`), its `FileBuffers` and its
  dictionary layer into the scratch on the worker's thread; `ScanScratch::open(ScanInputs, S)` goes, and `close(self)`
  hands nothing back. `store()`, `symbols()` and `parts()` still lend the scratch's own state to its owner (lint makes
  the request's host tables and reads the answers through them). [changed: REVIEW 29 Nov: C2: `store()` and `parts()` go; `symbols()` stays (the dictionary, not the store); section 5r]
- **No method takes a store.** `scan` loses `<S: Tables>` (the store is `Self::Store`); `ProjectTables::file_tables`
  takes the worker's `ScanScratch` in place of `&mut S` [changed: REVIEW 29 Nov: C2: it takes neither: one lent store writer per wanted relation and the worker's dictionary; and no method returns one]. Every `S` left is a value's own parameter (`ScanFile<'f, S>`,
  `FileAnswers<S>`, `RuleAnswer<S>`), fixed by the factory the edge injects.
- **Decision 7 settled: generic ports, per PATTERN.md.** The screen and the run stay static (`use-case-ports`' generic
  form): a `dyn` per cell read would cost about +0.7% on dagster (table spike.md:112) against perf row 39.

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 70 before, 70 after (51 USE CASES, 10 PORTS, 9 FACTORIES). 0 lines are listed private, each with its reason. USE CASES: `ScanUseCase` and `ScanWorkers`, with the scratch's calls its callers make (`ScanScratch::close`, `store`, `symbols`, `parts`; `FileAnswers::clear`). PORTS: `ProjectTables` and `CrossFileSink`, declared here because execute uses them, implemented by project. FACTORIES: `ScanUseCaseImpl`, its `new`, its impls and `ScanEnv`. Nothing goes private. [changed: CONSIST 28 Nov: now 72 public lines (53 USE CASES, 10 PORTS, 9 FACTORIES): `FileRefusal::{InputWithheld, OverBudget}`, project's R1] [changed: REVIEW 29 Nov: C2: now 71 public lines (50 USE CASES, 12 PORTS, 9 FACTORIES): `ScanScratch::store`, `parts`, `ScratchParts` and `RelationTable` leave, `HostTables` with `shapes` and `fill` comes in]

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **`CALLS` `Profile`** (dataflow.md D18; dataflow.py: `Profile` unreached): build 139's scan opens a ledger scope per rule step in a file [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
  (`scope`, executor check_session.rs:1561, moved to scan/use_case.rs); the listing's `# DATAFLOW` comment names it.
- The per-file inputs implement `PlanInputs<S>` with handles (D2, PICKS 29 Nov): the probe's execute body lends the screen a
  reader of the worker's store, then hands `run` the buffers mutably with no reader alive; it type-checks.

### 5r. No method hands out the store (REVIEW 29 Nov, bead ryo-fmx3.1.13.23.4.150; REVIEW-CHECKLIST.md C2)

C2 (agreed checklist): no method of a use case or port takes or returns the worker's store; per-worker state is made from the
injected factory into the worker's scratch. `ScanScratch::store(&mut self) -> &mut S` (checks/check-di.py) and
`ScanScratch::parts(&mut self) -> ScratchParts { store: &mut S, .. }` (the same store inside a struct) handed it out. Their
three callers each get what they made through it another way, build 139's mechanism kept:

| caller | made through `store`/`parts` | now | build 139 |
|---|---|---|---|
| lint, once per job | the request's host tables, text interned beside them (decision 13) | `open` makes them from `ScanInputs.hosted: &[&dyn HostTables]` (one per request, `RequestPlace` indexes it): per host relation one writer of the worker's store prepared from `HostTables::shapes()`, filled by `HostTables::fill(n, &mut dictionary, &mut writer)`, finished and kept in the scratch until `close`; `PlanInputs::hosted` reads them by `EnabledRule.request`; `ScanFile.hosted` goes | `visit` takes the caller's `host: impl FnMut(usize, &mut Run) -> Result<Tables>` (check_session.rs:880) and calls it in its set-up once per needed binding (`:957`), which runs `bind_tables` (check_session/hosted.rs:56-134) in the worker's run |
| lint, per file | the answer tables, read and released | nothing: answers are `S::Answers` (M1), read in place without the store; their words through `ScanScratch::symbols` | `Reported.rows` |
| project, per file | the file's project tables, through `ProjectTables::file_tables(.., &mut ScanScratch, &mut Vec<RelationTable<S>>)` | `file_tables(&self, file, notes, language, wanted, &mut Dictionary, &mut [&mut dyn TableFill])`: `scan` prepares one store writer per wanted relation, lends `fills[n]` for `wanted[n]` with the worker's dictionary, and finishes each into the file's table; `RelationTable` goes; `ProjectTables` and `ScanFile` lose their store parameter | `Layout::read_file` then `Layout::slice(&self, run, ..)`, writing into the worker's run (project.rs:159-260) |
| project, per file | packing the crossing rows `CrossFileSink::rows` took (`receive`, then `rows` itself after M3) | `scan` packs the crossing table (`Tables::pack`) and hands `rows(.., S::Packed, ..)` | `World::carry` packs inside `visit` (mechanisms.md M3) |

- **The fill form.** A port this crate calls is lent the worker's dictionary and a store writer as `&mut dyn TableFill`, as
  the language's `FactSource::fill(.., &mut Dictionary, &mut dyn TableFill)` is: columns come from the store's spare
  (`TableFill::take`) and go back by `column`, so no cell is copied outside the store (PATTERN.md section 8) and the `dyn`
  is the fill sink's, crossed per column (C5). PATTERN.md section 7's "never ... a dictionary layer as an argument of their
  own" reads against this; decision 14 asks the owner.
- **Crossings.** `HostTables` once per worker per request (its `fill` once per host relation), `ProjectTables` once per file,
  as before. No new per-cell crossing.
- **Who implements.** lint `HostTables` (build 139's `bind_tables` cell conversion: Text through the dictionary, File by the
  path's place in the run, a row naming a file not in the run left out; widths and kinds checked at its admission, so `fill`
  cannot fail); project `ProjectTables` (fills) and `CrossFileSink::rows` (packed). Listed in review.md "Needs other crates".
- **Tests.** `open_makes_each_request_host_tables_once` replaces `parts_lends_store_and_layer_at_once`; `host_tables_contract`
  is added beside the `ProjectTables` and `CrossFileSink` cases (tests.tsv).
- **Programs' revision, taken the same day (B3, C1).** domain/programs' REVIEW 29 Nov moves the binding into `Bind::bind ->
  BoundPrograms`, once per worker and language, "held by execute's scan use case (its `ScanEnv`)", and drops
  `ryo_programs::LanguageNumber` ("execute and screen number their own languages"). This crate's M8 line already says `open`
  binds; so `ScanEnv::Bind: ryo_programs::Bind` goes in at `new` (four collaborators, form B), `ScanInputs.rules` names the
  rules the worker's files enable (build 139's `needed` bindings, check_session.rs:897-905), `ScanLanguage.linked` is the
  `LinkedLanguage` `BindLanguage::Claimed` takes, and `ryo_execute::LanguageNumber` is a language's place in
  `ScanInputs.languages`. Wherever this sheet says `Programs::reads`, `input`, `emit`, `crossings` or `plan`, the call is
  now on the worker's `BoundPrograms` for the file's language. The 5j code block above is the 28 Nov form.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 149 boundary-contract tests through `run_file` | main `execution/tests/boundary_contract/**` (162 files) | **restated**, by group, against `scan`. They build main's `PreparedExecutionProgram`, `FileRunInput` and `FactsWorker`, which go; what they assert (rule order, intents, delivery, partiality, refusal order, shared walk, union rows) is behaviour this crate keeps. How many port is not checked (section 11) FACT 29 Nov: all 149 have a row (99 here; see section 11). [changed: FACT 29 Nov: was "by group"] |
| 54 execution use-case tests, 1 scenario | main `execution/src/inbound/use_cases/execution/**` | [changed: CONSIST 28 Nov: read one by one] 3 here (the empty request, `capability`, `dispatch`); 48 prove an operator's meaning and go to domain/operators; `edge_columns`, `errored_rule` to inbound/lint; `project_input` to project |
| 13 file-analysis tests | main `core/src/application/file_analysis/service_test*` | split: `visit`, `capture`, `failure`, `recovery`, `resident` restated against `scan`; `gating` to screen, `replay` to cache, `manifest` to project |
| 4 file-pass case tests (19 labelled cases) | main `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}` | **restated**: `demand` (a relation no running rule reads is not asked for) and `lifetimes` (rows released after their last reader) are the two properties this crate must keep |
| 22 scan scenarios, 3 tests | 133 `engine/src/inbound/use_cases/scan/{acceptance.feature, use_case_test*}` | **restated**: the scenarios "a relation no enabled program reads is never filled", "a file without a rule's anchor costs that rule no step", "a node whose input is empty in the file is never evaluated", "a table is made on its first read and once, however many programs read it", "a refused or partial relation is a fault, never empty rows" are this crate's contract tests; the operator-meaning ones (as-of, group-max, follow) belong to the operators sheet; the three work-allowance scenarios are not carried (no code on main or the tip) |
| 5 provider-fault tests | tip `X/check_session/refusal_test.rs` | carried as they are (they test `ProviderFault`, which is moved verbatim) |
| 4 fill tests | tip `X/reader_run/packet.rs` (`resolving_published_terms_...`, `reset_reclaims_a_local_population_...`, `a_relation_the_provider_does_not_advertise_...`, `a_diagnostic_identity_is_local_...`) | carried, private to the crate |
| 3 answer tests | tip `X/finish/answer.rs` 1, `X/finish/session.rs` 2 | carried; `closed_span_after_an_unlocated_node_places_the_finding` is the one test of locating rows while the tree is lent |
| twelve workloads, identical findings | evidence repository `build/ports/short-check.sh` | the regroup's gate; not a seam test |
| **missing** | — | a seam test that `scan` crosses the language once per file (row 24); one that a relation is filled at most once per file and only when read (row 12); one that `open` binds nothing (row 13: count `intern` calls on a frozen `Programs`) [changed: REVIEW 29 Nov: I3: M8: `scan_binds_nothing_after_open`, binding once at `open`, none per file]; one that `FileAnswers` is the only output (no write to project state); none exists on either side |


### 6n. Hot data stays in the store: zero allocations per cell, crossings equal to the cells read (NOCOPY 28 Nov, bead ryo-fmx3.1.13.23.4.116)

Owner, 28 Nov: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". PATTERN.md section 8 gives the five layers. These are layer 4 for `scan`. They are new,
since neither side has such a test.

**The fixture** (`tests/allocations.rs`, `tests/crossings.rs` and `tests/screen_file.rs`: three test binaries, one `#[test]` each,
so no other test's allocations are counted). It is built as
PATTERN.md section 7's testing line says: `ScanUseCaseImpl::<TestEnv>::new(..)`, where `TestEnv` names these collaborators:
- the table fixtures' `CountingStore` as `Stores` (a `StoreFactory`);
- the real `ryo_operators::RunService`, so the kernels run for real;
- a screen fake that answers `Run` for every pair.
A fixture language fills one relation of N rows through `&mut dyn TableFill`, by `take`, `push` and `column`. One prepared
program holds two rules:
- (1) a `select` whose predicate reads two columns of that relation in place, its output gathered by the store;
- (2) an antijoin of that relation with a computed table on a key column. This is the table spike C's keyed read, where
  `column_into` copied 2,007,200 cells on dagster; now it reads by cursor. [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M6): it copies its keys with `column_into` into the store's spare as build 139 does; the test counts that one copy (N key cells) and no other] [changed: REMOVED 29 Nov (owner, 29 Nov: "unless we can capture this as a tm violation we need to stub it out right now"; mechanisms.md M6 REMOVED): no copy: the keys are read through the store's `Copy` cursor; the test counts no copied cell]
The scheduler fixture runs one worker on the test's thread. The table fixtures' `CountingAllocator` is the binary's
`#[global_allocator]`.

| Test | What it asserts | Why |
|---|---|---|
| `scan_allocates_nothing_per_cell` | one warm-up `scan` of a file at N = 100,000; then the allocations of `scan` for a file at N = 1,000 equal those for a file at N = 100,000 (`AllocationCount::during`). The findings equal a plain expected table | allocations independent of N: no cell of the file is copied into anything `scan` owns |
| `scan_crossings_equal_the_cells_read` | on the same two files, per file: `owned_cell == 0`; `fact_cell + fact_at == 3 * N` (the select's two predicate columns plus the key column, each cell read once; the gathered output is the store's `gathered_cells`, not a read); `cell == fact_cell`; and `read`, `write`, `prepare`, `distinct`, `column` (the cursors) and `fact_read` are equal at N = 1,000 and N = 100,000 | the table spike C's counters (spike-c.md H10: `owned_cell` 0, `fact_cell` = `cell`): every per-cell crossing is an in-place read of a filled table, and set calls never scale with rows |
| `screen_file_lends_filled_relations` | execute's per-file view as `ScreenFile`: `facts(a)` then `facts(b)` (which fills `b`) leaves `a`'s reader readable. A second `facts(a)` fills nothing. Neither call allocates per cell | the screen's in-place read (screen sheet 5n): earlier readers survive a later fill (A5) |

Never in a release build: `CountingStore`, `Crossings` and `CountingAllocator` exist only under `ryo_table`'s `fixtures`
feature, a `[dev-dependencies]` entry (tm-entries.md 6c).

Tests a work order copies into `tests.tsv`:
```
-	-	scan_allocates_nothing_per_cell	crates/application/idiomatic-sh-ryo-execute/tests/allocations.rs	new
-	-	scan_crossings_equal_the_cells_read	crates/application/idiomatic-sh-ryo-execute/tests/crossings.rs	new
-	-	screen_file_lends_filled_relations	crates/application/idiomatic-sh-ryo-execute/tests/screen_file.rs	new
```

## 7. Perf gains it carries

From `perf-gains.tsv` (57 rows since the perf-gains review, SYS 28 Nov; read at 54). Rows whose crate column names execute, then the three the brief marks at risk, then rows whose
code sits in `visit` though another crate owns them.

| Row | Gain (measured) | State | What in the draft keeps it |
|---|---|---|---|
| 6 | three drivers joined (LOSS: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms) | live | No admission in this crate: `open` takes `Programs` already admitted and `scan` takes `EnabledRules`; nothing here re-shapes a request. The double admission (SDK `admit`, `entry.rs:477`, then `Batch::admit`, `batch.rs:384`) is lint's and programs' to make one |
| 9 | keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | live | No keep flag and no cache in any signature; a file's tree, words and bytes are borrowed for one `scan` and gone at its end; the memory budget reaches the store's constructor, not this crate |
| 12 | fill on first use (not measured) | live | The crate's private `PlanInputs::facts(relation, demand)` calls the lent file's `fill_columns` the first time a step or the screen reads a relation, once per file (`NumberedFacts::fill_columns`, `named.rs:77`; `fills_are_complete`, `:91`); nothing is filled up front. [ADV] **Blocked**: the fill writes into the worker's store, which operators' `FileBuffers` owns while `run` holds it (decision 8); and the table's `TableFill::column(&[CellWord])` makes the store copy each filled column the language built, where the tip's language pushes straight into the executor's `FilledColumn(Vec<CellWord>)`: a copy per filled cell, to be measured or removed on the table sheet |
| 15 | several files through one operator start (slower, +0.894 CPU-s) | lost | Nothing to keep: `scan` is one file; the interface does not batch files |
| 18 | typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | live | [changed: REVIEW 29 Nov: F1: M1: `RuleAnswer::Rows { rows: S::Answers }`, the store's packed answer rows, made once per rule per file by `Tables::answers` from the located table, as build 139's `typed`] `RuleAnswer::Rows { table: S::Table }`: one typed table per rule per file, handed up once in `FileAnswers`; no per-row callback (133's `FoundRows::found`). [ADV] The place is two columns of that table, not a field per row; built by `gather` and per-column writes with prepared shapes made once per worker, so no per-cell reader and no per-file shape copy (spike F8, D2) |
| 20 | one shared plan per reader, step results reused per file version (64.06 -> 52.95 CPU-s) | live | [changed: REVIEW 29 Nov: F1: M8: `open` merges the worker's reader plan once per worker, as build 139's visit set-up (`merged.add`, `:981`); `scan` runs every enabled rule over one `FileBuffers`, so a shared step is made once per file] **At risk.** `scan` runs every enabled rule of the file over one `FileBuffers`, so a step shared by two rules of the one plan is made once per file; the plan itself (equal steps merged, each rule an emit of it) is domain/plan's and domain/programs' and must arrive in `Programs`, not be merged in `open` (the tip merges per shard: `merged.add`, `:981`) |
| 38 | empty-run propagation (Django 16.28 -> 14.34) | live | Inside `Run::run` (operators sheet: "stops at the first empty gate"); this crate calls `run` per emitted root, never per step, and its `PlanInputs::facts` answers `Demand::Exists` without filling (the tip's `fill_len`) |
| 41 | known-empty before the step; per-node data flat at plan load (26.49 -> 18.14) | live | Same: the flat per-node data is `PreparedProgram`'s (operators), built once; the known-empty test is in `run`; `scan` adds no per-step crossing |
| 47 | old engine stages 1-9 (228.6 -> 32.6) | lost | Its two ideas live on as rows 7 and 19, both kept (below and the screen sheet) |
| 8 | pack lowered once per request (888 -> 586 M instructions) | live | **At risk.** `scan` takes rule ordinals into one prepared set, never a plan per rule; nothing in `open` or `scan` lowers |
| 13 | one frozen prepared set for every worker (ten cores fastapi 3.62 -> 1.38 CPU-s; prep 1.637 against 0.351 s) | parked: 89d13a19e | [changed: REVIEW 29 Nov: F1, F4: M8: not this crate's item (gate-outcome.md gives it to programs, symbols, screen, operators, lint, scheduler); `open` binds once per worker as build 139 does, and the host tables are made there from `ScanInputs.hosted` (section 5r); the frozen set is a later iteration] **At risk.** `open(ScanInputs { programs, screens, .. }, store)` builds a worker's scratch from a shared, frozen set (`Programs::plan`, `Programs::symbols`, `Programs::reads`) and binds nothing: `bind`, `BoundRequirements::bind` with `run.sym`, `merged.add` and `Exec::new` (`:952-990`) are programs' `load` and screen's `prepare`; `open` holds no `&mut Programs`, so it cannot rebind. What is left per worker is request data only: the request's host tables made in the worker's store (`ScanFile.hosted`), which the tip also does per shard (`host(binding, &mut run)`, `:957`). [ADV] And one scratch per worker, not per language: one `FileBuffers`, one dictionary layer, one set of prepared shapes per worker; per-language scratches would have multiplied each by the languages a worker reads |
| 7 | file-local rules leave the cross-file phase; inputs released after the last reader (dagster 26.13 -> 22.12; 1,245 -> 477 MiB) | live | `CrossFileSink::rows` is sent only what the plan's cut says crosses; file-local rules answer in `RuleAnswer` and send nothing. [ADV] Keyed by `CrossingOutput`, so equal crossings of several rules are carried once per file, as the tip's `identify` does; the first draft's per-(rule, input) key would have carried them once per rule |
| 22 | columns and indexes once per file version (-5.6 s) | live | `scan` is called once per file version (aliases are lint's mapping); one frame per file serves every rule (`frame.get_or_insert_with`, `:1556`) |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | live | `scan` lends the file once (`reader.visit`, `:1621`); screen, fill and every rule read through that one lend |
| 37 | pools for columns and tables (-14 to -17%) | live | [changed: REVIEW 29 Nov: F1: DI 28 Nov and C2: `open` makes the worker's store from the injected `StoreFactory::worker(share)` and `close` ends it on that worker; no call hands the store in or out] `open` takes the store by value, `close` returns it: a table is made and released on one worker. [ADV] Holds only once operators' `FileBuffers`, which receives the store, gives it back (`into_store`) and lends it (`store`) |
| 49 | requirement cache per prepared program and reader | live | moves to the frozen `Screens` (screen sheet: "perf row 49 now lives in `Screens`"); `scan` only reads it |
| 50, 51 | file versions shared by inode and content; absence known from the read | live | `ScanFile.read` is the corpus's `FileVersion` or `CorpusError`; `versions` and its `std::fs::read` leave this crate |
| 54 | `PoolBudget::for_workers` | live | the store's constructor (store sheet); `dispatch`'s call at `worker.rs:194` leaves |
| 39 | native reads as columns (django 16.29 -> 13.93 CPU-s) | live | [changed: REVIEW 29 Nov: F1: the row names this crate and had no line] every read in `scan` is static: `ScanEnv::Run: Run<Store>` and the store type fixed by the injected factory (`ScanWorkers::Store`), so a kernel reads cells through `Tables::Reader` and `ColumnRead::at` inlined, never `dyn`; the language interns into the worker's dictionary (`ScanScratch::symbols`), so no symbol cell is translated (decision 9; symbols decision 3) |

Row 20 depends on review B4 (one pack plan; `rule_plan` and `SharedSteps` private or gone on the plan sheet): `open` reads
the one merged plan through `Programs::plan()` and merges nothing.

**History against the draft (aim 3).** Would have landed inside this crate alone: row 9 (`887a8531e7`, keep switch and
parse cache removed: nothing of either is in a signature), row 22 (one frame per file version), row 24 (one lend per
file, inside `scan`), row 12's per-file cache (`4b6cf1c93b`: the cache is private behind `PlanInputs` and
`ScreenFile`, decision 4, once the language's `fill_columns` exists), the reverted two-step fill (`1cfebbdfe3`,
`d0b8ea76b6`: the order of fill and screen is inside `scan`), and row 7's per-file half (what a file carries, from
`Programs::cut`). Would still cross: row 12 as a whole (operators' `PlanInputs::facts`, screen's `ScreenFile::facts`,
language's `FactSource::fill`; review section C), row 13 (programs, symbols, operators, screen, store, scheduler), row
18 (`a28abaab18`: the packed answer is the store's table form, so the packing lands in outbound/store and this crate
only hands `S::Table` up [changed: REVIEW 29 Nov: H2: M1: `S::Answers`, packed by `Tables::answers`, which this crate calls once per rule per file]), row 20 (`5aee5787c1`: plan and programs build the shared plan), row 37 (the store's pools;
`open`/`close` already carry the store by value, so no signature here changes [changed: REVIEW 29 Nov: H2: the factory is injected at `new` and `open` makes the store, so a pool change is the store's alone]), row 6 (admission: lint and programs),
rows 50 and 51 (corpus, plus execute's content grouping for row 50).

## 8. Benchmarks that cover it

| Benchmark | Where | Reaches for today | After the draft |
|---|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` (and `tm`) | tip `X/../benches/lint_image` (own workspace) | the SDK only (`ryo::languages::Language`, `Linter`) | unchanged: they call the SDK; nothing in this listing is named by them. They are the measure of "not lost" for every row in section 7 |
| the twelve workloads and the bar table | evidence `build/ports/short-check.sh`, `build/tm-int/scripts/window-nine.sh` | the built binaries | unchanged |
| the node-counter readers | tip `crates/ryo/crates/benchmark/src/application/profile_evidence.rs:325`, `.../outbound/engine/adapters/local/writer.rs:24` | the tracing event `ryo::node_counters` with fields `runs`, `nodes`, emitted by the SDK from `Clock` (`entry.rs:404-405`) | lint emits the same event from the sum of `ScanCounters::{step_runs, nodes_made}`; target and field names must not change. [ADV] **Blocked**: the tip counts both per file in every build (`exec.stats.total_runs`, `exec.made`, below); operators' draft keeps its counters crate-internal outside the `ryo-profile` binary, so `scan` has nothing to fill them from (needs operators) | [changed: ADAPTERS 29 Nov: owner "feature flags should be different adapters passed in"]
| the facts bench | main `execution_runtime/benches/performance/facts/bench.rs` | `FactsPort` memory and spill adapters | gone at the tip; its subject is the store's (store sheet), not this crate's |
| `benchmark/benches/performance/execution` | both sides | the benchmark crate's own process-execution port | not this crate (same word, different thing) |
| a per-file bench | — | — | none on either side: nothing measures one `scan` alone. The instruction counts by crate (`price.py`, `price-root-split.py`) are the only per-crate measure the gate has |

[ADV] Where the tip takes the two counts the event carries, per file, in a product build:
```
clocks.node_runs += exec.stats.total_runs;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1651
clocks.nodes_made += exec.made.iter().filter(|made| **made).count() as u64;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1652
```

## 9. Checks
IMPORTS: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per file

- Directions: `application` may import `domain` and `outbound`, and `screen` before `execute`: table, symbols, relations,
  operators, plan, programs and tree are domain; screen is the lower application crate; language and corpus are outbound. From
  `plan` it names only `StepCount` (review B3). It imports no `ryoql` (the programs carry everything), no `project`
  (project imports this crate: `CrossFileSink`, `PartialRead`, `RuleAnswer`, `ProjectTables`), no `scheduler` or `cache`
  (lint's). Made 28 Nov: it imports `tree` (domain), for one concrete type used privately: the language's
  `NumberedReader::visit(.., &mut ryo_tree::FileTree, ..)` writes the file's tree into a tree the caller hands in, and
  `NumberedFile.tree` is that `FileTree`; the scratch keeps one and reuses it for every file. It no longer imports
  `store`: tables stay generic (`S: Tables`) and no store type is named, publicly or privately.
- Same-layer imports (review B10): this crate imports `screen` and is imported by `project`, both application ->
  application edges that PLAN section 4 does not allow and `check-graph.py`'s MAY does. The draft assumes the owner
  ratifies "same-layer imports allowed when acyclic" (decision 6).
- No layout word in a signature: answers are `S::Table`; no `Vec<u64>`, `Box<[u64]>`, `cols`, `Rc<Table>`; no slot, no
  `World`, no `Run`, no `Batch`.
- Crossing frequency: [ADV] `open` and `close` once per worker; `scan` once per file version; the port once per file;
  `ScreenUseCase::screen` once per file; `Run::run` once per emitted root per file (inside); the language's lend once per file. Nothing per row or per
  cell crosses this crate's boundary. Store type fixed at compile time (`S: Tables`); the screen and the run generic. The
  two `dyn` left are once per file or less: the language's numbered reader (the language sheet's shape) and
  `&dyn ProjectTables<S>` [changed: REVIEW 29 Nov: C2, C5: `&dyn ProjectTables` (no store parameter), and `&dyn HostTables` once per worker per request, both crossed per call; their `&mut dyn TableFill` per filled column, the fill sink's]. [ADV] A third, `&mut dyn TableFill`, is crossed once per filled column. Inside `scan`,
  per cell, only today's work remains: building an answer reads the emit's rows through column cursors and gathers
  (never a reader or a shape made per cell or per file: spike F8, D2), and no symbol cell is translated: a language
  interns into the worker's layer (symbols decision 3, Made 28 Nov; measured at the gate, row 39).
- nu-hex inside: `src/inbound/use_cases/scan` (the trait and impl), `src/outbound/project_tables` (the port), `src/domain`
  (answers, refusals, counters). The tip's executor is flat `src` with its own narrower lint table (PLAN 10.5): the crate must
  take the workspace's lints.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **How a file comes in: `scan` lends it, or is handed a lent file.** Example: the first draft's `scan(.., file:
   FileFacts<'_>, ..)` is 133's hand-off, but at the tip the language owns the per-file loop (`NumberedReader::visit` calls
   back once per file, `named.rs:161`) and the tree it lends dies with the callback (`check_session.rs:1095`). Why: if `scan`
   takes a lent file, lint must call the language and compute each file's demand itself, and locating rows, named tables and
   project-layout tables would have to happen in lint's callback, outside this crate. What we get: `scan(ScanFile)` with the
   file's identity and bytes; this crate asks the language once per file (row 24) and keeps "one file" whole. **Recommend: `scan`
   lends the file**, through whatever single lent-file shape the language sheet settles (`NumberedFile` today).
   Accepted 29 Nov (owner: accept all picks for now): `execute` asks the language for the file itself; "one file" stays in one crate.
2. **No binding in `open` (the frozen set).** Example: every shard of `dispatch` runs `bind` for every binding and merges a
   new shared plan (`check_session.rs:952-990`), interning into its own `Run`. Why: that is perf row 13's lost prep (1.637 s
   against 0.351 s; ten cores 3.62 -> 1.38 CPU-s) and row 20's plan built per shard. What we get: `open(&Programs, ..)` with no
   mutable access to programs; binding, requirement interning and the reader plan are domain/programs' `load`, once per
   language, and the screens' `prepare` (the programs and screen sheets already draft it so). What stays per worker is only
   request data: numbering the request's host tables into the worker's store (`ScanFile.hosted`), as the programs sheet
   assigns to execute. **Recommend: as drafted.** Check when the programs sheet is agreed: `Programs` frozen, `Send + Sync`,
   no `Rc`, symbols frozen with it.
   Accepted 29 Nov (owner: accept all picks for now): no binding when a worker opens: the prepared rules are frozen and only read; binding and the reader plan are programs' load, once.
   [changed: MOVE 29 Nov (owner, 29 Nov: "take what we already learned and just put it into a sensible architecture"; mechanisms.md M8): `open` binds the worker's programs and merges its reader plan, once per worker, as build 139's visit set-up does (`check_session.rs:951-991`); programs owns the binding code and execute calls it at `open`. The frozen set every worker reads (perf row 13, a parked prototype, never measured on build 139) is a later perf iteration. The pick above is withdrawn.]
3. **Where cross-file data crosses a file.** Example: `visit` writes into `World` itself (`contribute`, `:1563`;
   `insert_empty`, `:1526`; `world.unavailable`, `:1502-1506`) and calls `Layout::slice` (`:1426`). Why: project is above
   execute, so execute cannot name project's types; and a file must neither write the cross-file state nor reach into it.
   Going up is settled with the project sheet: this crate's `CrossFileSink<S>` (`rows`, `none`, `notes`, `manifest`) is
   implemented by project's `FileHandover`, which its `receive` packs per file (OWNER 28 Nov no Option; was one
   `FileAnswers.carried: Option<Carried<S>>`). Coming down is **in conflict between the two sheets**: the project sheet (its decision 4) gives the tip's
   `project::Layout` (`project.rs:21`, with `slice`, `read_file`) to this crate, while `Layout` is built from `collect`, the
   project population the project sheet keeps private (`project::layout` calls `collect`, `project.rs:52-120`). Two options:
   (a) this crate owns `Layout` and builds it per request by calling `collect`'s code, so the population is built by two
   crates; (b) whoever builds the population once per request lends each file its slice through `ProjectTables`, declared
   here. **Recommend (b)**, with project implementing the port, so one crate builds one population; the alternative of moving
   the two ports down into domain/plan puts run-time tables in a domain crate that has no store.
   Accepted 29 Nov (owner: accept all picks for now): `project` gives each file its share of the cross-file data, through `ProjectTables`.
4. **One per-file fill behind two fact ports.** Example: the tip's content screen fills facts through a closure
   (`contents.excludes(.., |out| ..)`, `:1175`) and the steps through the executor's `Provider` (`packet.rs:471`), sharing one
   `Lazy` per file (`packet.rs:35`). The screen sheet drafts its own port, `ScreenFile` (`column_into`, `rows_known`, `words`, `any_word`,
   `complete`, `tree`), and operators draft `PlanInputs`; this crate implements both. Why: fill on first use (row 12) holds
   only if both read through the same per-file cache; two caches would fill a relation twice. What we get: one private
   per-file object implementing `PlanInputs`, `Resources` and `ScreenFile`, so the first read by either fills and the
   second reuses. **Recommend: keep the two ports as drafted** (the screen's asks things a kernel never does: `rows_known`
   without filling, the certified projections) **and require one cache behind them**, with a seam test that a relation is
   filled at most once per file whichever side reads first.
   Accepted 29 Nov (owner: accept all picks for now): two ports, one cache behind them, with a test that a relation is filled at most once per file.
5. **Answers as store tables, not packed rows.** Example: the tip hands up `Reported { rows: Vec<answer::Row> }` with `Row {
   layout: Arc<Layout>, words: Box<[u64]>, place }` and a shared `Arc<RwLock<Words>>` dictionary (`answer.rs:18, 101`). Why:
   `Box<[u64]>` is a layout word, and the lock is shared by every worker. What we get: `RuleAnswer::Rows { table: S::Table }`
   read and released through `ScanScratch::store`, words decoded through `ScanScratch::symbols`, all on the worker. The cost:
   lint must decode before `close`. **Recommend: store tables.** Made 28 Nov (owner: make it now): store tables. Measured at the gate: row 18 on
   dagster, peak memory and retained answer bytes no worse than build 139 (the tip's retained answer rows 58,324,039
   bytes).
   [changed: MOVE 29 Nov (owner, 29 Nov: "i thought the entire point of this was to take what we already learned and just put it into a sensible architecture that would allow us to continue iteating on perf"; mechanisms.md M1): packed answer rows as today, owned by store: one `Row { layout, words, place }` per kept row, the layout shared per emit and the words in the answer dictionary behind its lock (`answer.rs:16-30`, `:100-105`, `:293-340`; `report.rs:5-9`), held in the store's `AnswerRows` (`Tables::Answers`, made once per rule per file by `Tables::answers` from the located table); `RuleAnswer::Rows { rows: S::Answers }`. Row 18 (retained answer rows 329 -> 58 MB) is these rows. Answers as store tables is a later perf iteration. The pick above is withdrawn.]

6. **Same-layer imports (review B10).** Example: `ScanUseCaseImpl::new(Sc: ScreenUseCase, R: Run)` and
   `ScanInputs.screens: &Screens` name application/screen, and project's `impl CrossFileSink for FileHandover`
   and its `impl ProjectTables` name this crate; PLAN section 4 lets application import domain and outbound only,
   while `checks/check-graph.py` lets application import application. Why: the screen runs inside the file's lend
   (decision 1), and the cross-file hand-over must have one type on both sides (decision 3); removing the edges means
   moving the two ports down into a domain crate that has no store, or a port per edge. What we get: the drafts as
   written, acyclic (screen < execute < project). **Recommend (the review's first option): ratify "same-layer imports
   allowed when acyclic" and write it into PLAN section 4.**
   Accepted 29 Nov (owner: accept all picks for now): same-layer imports are allowed when there is no loop (`execute` calls `screen`; `project` reads `execute`'s output), written into the plan's import rules.
7. **Main's observer port: not carried.** Example: `ObserverPort { fed, totals, handed, handovers }`
   (`execution_runtime/src/outbound/observer/interface.rs:25` on main, ledger row 85), set by core's lint use case
   (`use_case.rs:170`, `counting`) and read by counting tests; the tip has no reader of per-step fed rows or per-file
   handover counts (its counters are `Clock`, read through `entry.rs:404-405`). Why: the owner's rule that a designed
   contract is not removed on dead-code evidence without asking. Options: (a) per-file counts come back by value in
   `ScanCounters` (drafted) and the per-step fed rows go; (b) `ScanCounters` gains a per-rule, per-step count, written
   only under `bench-hooks`. `DigestPort` (row 79) is not in question: its job, a digest for the kept cache, is
   `ryo_cache::KeyWriter`. **Recommend (a).**
   Accepted 29 Nov (owner: accept all picks for now): main's per-step observer is dropped; per-file counts are kept in `ScanCounters`.
8. **[ADV] Who holds the worker's store while a file runs.** Example: operators draft `FileBuffers::new(S)` (the store
   moves in) and `run(.., &mut FileBuffers<S>, &mut impl PlanInputs, ..)` with `PlanInputs::facts(&self, ..)`; the
   language fills into `&mut dyn TableFill`, i.e. a writer of that same store; and this crate must also write answer and
   carried tables, lend the store to `ProjectTables::file_tables(.., &mut S, ..)` and hand it back at `close`. With the
   store inside `FileBuffers` and `FileBuffers` borrowed by `run`, none of these can happen during a run, and
   `FileBuffers` lends the store to no one even between runs. Why: one store per worker (row 37, row 54). Options:
   (a) `FileBuffers` lends and returns its store (`store(&mut self) -> &mut S`, `into_store(self) -> S`) and `run` passes
   the store to the inputs when it asks for a relation (`PlanInputs::facts(&mut self, RelationInput, &Demand, &mut S)`
   returning a table handle the kernel reads through `S::read`), so the fill writes into the one store; (b) a second store
   handle per worker for facts only, which divides the pool budget and makes tables cross stores. **Recommend (a)**; it is
   the `PlanInputs::fill` the operators listing's own comment on `run` already names but does not list.
   Accepted 29 Nov (owner: accept all picks for now): one memory pool per worker, lent back and forth between running a rule and filling facts.
9. The scan use case holds the screen and the run as type parameters, against Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Settled 28 Nov (DI, bead .114): **generic ports, per PATTERN.md** (rule 3: collaborators injected at `new` as generic parameters; this one, holding screen's service, takes one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it). A `dyn` per cell read costs about +0.7% on dagster by the table spike (spike.md:112), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests on static reads; `use-case-ports`' generic form admits it. [changed: CONSIST 28 Nov: numbered here so every decision has one number, DECISIONS.md]
10. **Build 133's `WorkNotice` and work allowance (UNKNOWNS.md U-OWN-05).** Example: build 133 told a rule when its work in a
   file passed a budget; neither main nor the tip has the code, so this sheet dropped it without asking. Why: the memory
   budget (`MemoryPort`) and the per-file counts (decision 7) cover the need today. **Recommend: no; a later feature.**
   Accepted 29 Nov (owner: sure.): not brought back; recorded as a later feature (section 11).
11. **Three build 133 contracts with no fate (UNKNOWNS.md U-OWN-07).** Example: `FileScanUseCase` (the seam's per-file scan),
   `TextIds` (the SDK's text ids for a provider) and `PlanCodecPort` (a plan's bytes; a step written to a diagnostic stream)
   exist only at f0219b3b3. **Recommend: `FileScanUseCase` superseded by this crate's `ScanUseCase`, `TextIds` by
   domain/symbols' intern (`TextId`), `PlanCodecPort` dropped (plans are prepared once per load in memory; the cache keeps
   findings only, outbound/cache 14.4).**
   Accepted 29 Nov (owner: sure.): as recommended; each fate is a row of PLAN.md section 4 (ledger.tsv holds main's and the tip's traits only, check-ledger.py).
12. **Build 133 scenarios of the restored files (UNKNOWNS.md U11-06).** Example: 16 of build 133's scan scenarios and 8 of its
   load scenarios are not carried (application/execute moves.tsv:26, domain/programs moves.tsv:14, :43). Why: a behaviour
   that still exists keeps its proof. **Recommend: restate the ones whose behaviour still exists; leave the allowance,
   statistics, pack-identity and cached-pack scenarios at build 133.**
   Accepted 29 Nov (owner: sure.): restated: as-of (3), group-max, group-ordinal and follow as domain/operators' operator tests; written rows made once, keyed fills (2), the field test, the empty-by-keys join, a key asked twice and the own tree's embedded elements as this crate's scan scenarios; the rule set, the keyless join, 65 columns and a fixed name stated twice as domain/programs' load scenarios (17 rows); the allowance (3), statistics (2), pack-of-another-engine and cached-pack scenarios stay at f0219b3b3.
13. **Host text cells (dataflow.md D15).** Example: `ScanScratch::parts().symbols` was `&Dictionary`, so lint could not intern
   a host row's text into the worker's layer while making the request's host tables in `scratch.store()`. Why: build 139's
   `bind_tables` interns host text into the worker's run (`run.sym`, check_session/hosted.rs:111-114). Options: (a)
   `ScratchParts.symbols: &mut Dictionary`; (b) lint interns every host word before the load. **Recommend: (a), build 139's way.**
   Accepted 29 Nov (owner: sure.): (a): `ScratchParts { store: &mut S, symbols: &mut Dictionary }` (api.txt).
   [changed: REVIEW 29 Nov: C2: the pick holds, the vehicle changes: `ScratchParts` handed out the store, so it goes; the worker's dictionary is still lent mutably beside the store's writer, now by `open` to lint's `HostTables::fill(n, &mut Dictionary, &mut dyn TableFill)`, which numbers each host Text cell as build 139's `bind_tables` does (`run.sym`, check_session/hosted.rs:111-114); section 5r]
14. **The fill form for ports this crate calls (REVIEW 29 Nov, C2).** Example: with no method handing out the store (C2),
   lint's host rows and project's per-file tables reach the worker's store through `HostTables::fill(n, &mut Dictionary,
   &mut dyn TableFill)` and `ProjectTables::file_tables(.., &mut Dictionary, &mut [&mut dyn TableFill])` (section 5r), the
   form the language's `FactSource::fill(.., &mut Dictionary, &mut dyn TableFill)` already has. Why: PATTERN.md section 7
   says a method never takes "a store, a factory or a dictionary layer as an argument of their own"; a store writer is not the
   store, but the dictionary is the worker's layer. Options: (a) a port this crate calls is lent the worker's dictionary and a
   store writer for the call, as the language fill is, and PATTERN.md section 7 says so; (b) the implementers hand cells as
   text and this crate interns them, so the ports carry an owned list of cells (against PATTERN.md section 8) and lint's and
   project's cell conversions move here. **Recommend (a)**: it is build 139's shape (`bind_tables` and `Layout::slice` write
   into the worker's run), nothing is copied, and the `dyn` is the fill sink's.
   Accepted 29 Nov (owner: "sure whatever those look fine"): execute lends `HostTables::fill` and `ProjectTables::file_tables` the worker's dictionary and the store writers for one call, as build 139 writes into the worker's run; PATTERN.md section 7: lent within one call, never kept (pick 1).

## 11. Not checked

- **Other sheets.** outbound/language and outbound/corpus now exist and define every name this listing takes from them
  (`check-types.py`, 28 Nov). The programs, screen and project sheets were read in their 28 Nov drafts; the screen sheet's
  revision takes operators' `RuleOrdinal`, so the rule key is one across the four sheets.
- **needs domain/plan:** `StepCount(pub usize)` becomes `StepCount(pub u64)` (review B3).
- **needs the ledger (not a sheet):** row 126 (`RunDecisions`) names inbound/describe; its fate is now on this sheet.
- **Project's request R1** (two cross-file refusals in `FileRefusal`: a withheld input and over budget) [changed: CONSIST
  28 Nov: applied: `FileRefusal::InputWithheld { file }` and `FileRefusal::OverBudget` are on api.txt; one refusal type for a
  rule's failure, whether in one file or across files].
- **The binding.** The tip's binding (rule x host tables) is one ordinal only if one load has one set of host
  declarations, which the programs sheet assumes and does not prove. How lint maps an ordinal back to (request, rule,
  slot) is not checked.
- **The 149 boundary-contract tests:** counted, not read one by one; how many can be restated against `scan` is not known.
  The 54 use-case tests were read one by one and placed by what they prove [changed: CONSIST 28 Nov]. The 22 scenarios of 133 were read by title only. FACT 29 Nov: every one of main's 149 boundary-contract tests (61 files under `@f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/`, `#[test]` counted per file) now has one tests.tsv row: 99 here, 38 application/project, 10 domain/plan, 2 domain/programs, all restated; the 11 of `project_phase/{cutting,rewrites,lineage}` had none and were added (plan 10, project 1). checks/tests-coverage.py enumerates only the tip and restored files, so these were matched by a per-file count. Build 133's 22 scan scenarios: 6 restated here, 16 stay at f0219b3b3 (tests-coverage.tsv "not restored"). [changed: FACT 29 Nov: was "counted, not read one by one"]
- **The middle of `visit`** (`:1130-1374`: provider facts and words, the content screen with `populate`, the lazy fills,
  partial coverage, named tables, operator columns) was read in outline, not line by line; how much of it is screen's against
  this crate's is decided by the screen sheet and not verified here. FACT 29 Nov: the work orders give every line of the range one owner (checks/coverage.py): `check_session.rs` 1009-1178 and 1184-1645 go to this crate's `scan/use_case.rs`, only 1179-1183 (the `Demand` handed to `populate`) to the screen's `types.rs`; inside the range the screen is reached by calls only (`contents.excludes` at `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175`, `screen.exclude` at :1286), with the fill between them at :1223 (`packet.fill_numbered`), the order mechanisms.md M15 keeps. [changed: FACT 29 Nov: was "not verified here"]
- **Hosted tables keyed by `File` cells** are numbered per worker today through `run.paths` (`batch.rs:623-637`); the draft
  has the caller make them once per worker and request through `ScanScratch::store` [changed: REVIEW 29 Nov: C2: `open` makes them from lint's `HostTables`, which numbers a File cell by the path's place in `ScanInputs.paths`]. Whether a File cell's number is the same
  in every worker (the run's `FileId`, assigned by lint) is assumed, not checked. FACT 29 Nov: it is: a hosted File cell is numbered by its path's place in `run.paths` (`@2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:628` to :633), and every worker's run shares that one list (`local.run.paths = Arc::clone(paths)`, `@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:148`, and :84), the session's sources in order (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:896`). So a File cell's number is the same in every worker. [changed: FACT 29 Nov: was "assumed, not checked"]
- **[ADV] `open` per worker for all languages.** The tip dispatches per language (`dispatch` and its shards run once per
  reader) with a fresh `Run` and pool share per shard; the draft opens one scratch per worker over every language, which
  lint's sheet already assumes ("`ScanUseCase::open` once"). Whether one worker scanning files of mixed languages costs
  more than the tip's per-language rounds (a larger `FileBuffers` touched, several readers open) is not measured.
- **[ADV] `ScanInputs.unclaimed`.** Settled 28 Nov (reconcile): the screen sheet drafts `prepare_unclaimed(&Programs)`
  for files no language claims (the tip's screens kept per reader, `None` included); no `ScreenLanguage` is made for them.
- **Line and column location** is drafted inside `scan` because the tree is lent; whether `FindingCoordinates` needs more than
  the tree and bytes (`answer.rs:199`) is not checked. [changed: CONSIST 28 Nov: checked: it needs the bytes and an offset
  only (`coordinates.rs:16`), so it moves to domain/tree as `ryo_tree::Locate` (concept `locate/`), the one home execute
  and project both call (project decision 8)]
- **The tip's `Clock` timings** (`prepare`, `read_parse`, `screen`, `evaluate`, ...) are dropped from the contract on the claim
  that only `node_runs` and `nodes_made` are read outside the executor (found in `entry.rs:404-405` and the two benchmark
  files); other readers of `Clock` under `bench-hooks` were not searched. FACT 29 Nov: no reader of the executor's `Clock` exists outside `crates/executor` at 2a207464c (`git grep -w Clock`: the command line's `cli/src/timings.rs:178` and the harness's `benchmark/src/application/measurement/phases.rs:11` are their own structs of that name). [changed: FACT 29 Nov: was "other readers ... were not searched"]
- **Checks.** `check-quotes.py` and `check-types.py` were run over the folder after this revision (counts in the final
  report); no type of this listing is defined twice. The revision added no quote.
- **Tastemaker** entries for the new crate (`crate-execute`, `nu-hex-execute`, a `fact-reads-through-lookup` like main's lines
  73-74) are not drafted here; the stale tip line 71 is reported, not fixed.
- **133's `WorkNotice` and work allowance**: dropped because no code exists on main or the tip. [changed: PICKS 29 Nov:
  decision 10, accepted 29 Nov (owner: sure.): not brought back; a later feature, measured on its own when it comes]

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- `ScanEnv` gains `PrepareScreens` (screen's and lint's REVIEW item 1 / 4, M14), `Profile` (operators' item 4) and `Locate` (tree's item 3); `ScanUseCaseImpl::new(E::Screen, E::Run, E::Stores, E::Bind, E::PrepareScreens, E::Profile, E::Locate)`. No `ProfileService` or `LocateService` is named in this crate. [superseded: PROFILING 29 Nov: O2: the dormant step ledger is dropped (profiling.md section 7); the injected instruments kit's points replace it (domain/measure)]
- `open`, per worker: seeds the dictionary with `Dictionary::seeded(programs.symbols())` (M12; symbols' item 1, 8), binds once per language of `ScanInputs` and once for unclaimed files (`Bind::bind`, programs' item 1; `clocks.prepare` around it is `ScanClocks`, M18), keeps each `BoundPrograms` (its merged program and `StepNodes`, plan's item 2) in the scratch, then prepares each language's screens with `prepare_screens(programs, &bound, ScreenTarget::Claimed(&language.screen), &mut dictionary)` and the unclaimed ones with `ScreenTarget::Unclaimed` (screen's item 1). `ScanInputs.unclaimed` and `ScanLanguage.screens` are gone; `ScanLanguage.screen` is the language's `ScreenLanguage`, built by lint. The dictionary lent into `bind` and `prepare_screens` is drafted to the picks of programs 8.10 and screen 9.7 (DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) on the owner).
- Per file: `screen` twice with the same `rules`, `scratch` and `verdicts`, `ScreenPass::Contents` before the fill and `ScreenPass::Checks` after it (M15); the `ScreenFile` view's `read_in_part` answers before the fill what build 139 knows then (`failed`, `unknown_permission`, recovery). The language's `FactSource::fill`, `named` and `render` are handed the visit's `NumberedFile.fact_words` (the file's own words, build 139's `fact_words`, check_session.rs:1223), not the worker's dictionary (outbound/language's item 5); the operators' `FileResources.words` stay the worker's.
- `PlanInputs::fill` takes `&mut FileBuffers<S>` and writes the filled relation through the buffers' `prepare` and `write` (operators' item 1); `FileBuffers::ended` is called once per file. A crossing is packed here (`FileBuffers::pack`) before `CrossFileSink::rows(.., S::Packed, ..)`. [changed: PICKS 29 Nov (operators 5.10, owner 29 Nov: "that should be DI'd in"): the worker's store is the buffers' alone, made from the factory this crate injects (`FileBuffers::open(&stores, share)` in `open`); every store call this crate made (host tables at `open`, the language and project fills through `HostTables::fill`/`ProjectTables::file_tables` writers, `Tables::answers`, `Tables::pack`, readers for the screen, `release`) goes through `FileBuffers::{prepare, write, read, answers, pack, population, release}`; was "through `FileBuffers::store` (.. the lend itself WAITING operators 5.10)" and `Tables::pack`]
- Host tables: lint's private `RequestHosts` implements `HostTables` (execute's item 1); `open` fills them through `HostTables::fill` (lend DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) execute 10.14). Lint decodes answers through `ScanScratch::symbols`.
- The screens' `fixtures` feature is a dev-dependency here, to run `screen/fixtures/contract.rs` (screen's item 1). tests.tsv gains `one_path_seen_under_two_corpus_values_with_one_disk_identity_is_read_once` (corpus' item 3: this crate keeps build 139's `versions` grouping). M33's helper is `SpreadUseCase::spread` (scheduler's item 6). `ReaderPlan`'s code is programs' (`bind/service.rs`) and plan's (`logical`), not this crate's file (plan's item 2, programs' item 6).
- moves.tsv: rows 47 and 100-103 (answer.rs into the store's `answer_rows/value.rs`) now cite outbound/store, which claims them (store's item 3); row 68's note no longer says the language interns into the worker's layer (M13; the per-file translation's owner DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) store 13.8); every test-group destination follows the one rule `<x>_test/<group>/test.rs` (127 rows).

## FIXES 29 Nov (bead ryo-fmx3.1.13.23.4): row 13's seam on the listing (levers.md L7)

[changed: FIXES 29 Nov: was `ScanWorkers::open<'p>(&self, ScanInputs<'p>, WorkerShare) -> ScanScratch<'p, Self::Store>`, with no place
that lives for one call and that every worker reads]
- **The seam.** `ScanWorkers::Shared<'p>: Sync`, `share(&self, ScanInputs<'p>) -> Self::Shared<'p>` (once per call, by lint, before
  it spreads the jobs) and `open(&self, &'s Self::Shared<'p>, WorkerShare) -> ScanScratch<'s, Self::Store>` (once per worker).
  `ScanUseCaseImpl<E>::Shared<'p> = ScanInputs<'p>`.
- **Behaviour unchanged (move, not redesign).** At build 139 `share` moves the inputs in (they are borrows) and binds nothing.
  Each worker's `open` binds its programs, merges its reader plan, prepares its screens, seeds its dictionary and makes its
  host tables, exactly as section 5j and decision 2 say, as build 139's visit set-up does (check_session.rs:883-991; M8, M12,
  M14). No figure moves: the ten-worker cells stay at build 139 (gate-outcome.md).
- **What it buys.** Row 13 (the frozen prepared set) can land later inside this crate: `Shared` holds the bound programs, the
  screens and a frozen call-level dictionary (`Dictionary::freeze`, each worker `FrozenDictionary::layer()`), and `share`
  does the bind once. No listing line changes then, only `Shared`'s type and two bodies here, beside the private `Sync` work
  in operators and screen (levers.md L7, section 5).
- **Crossing.** `share` once per call; `open` once per worker; static (form A/B, the use case is `LintEnv::Scan`). `Shared`
  borrows what `ScanInputs` borrows, so nothing is copied. No `Option`, no bare primitive.
- **Test.** `share_binds_nothing` (tests.tsv, seams group) counts `intern` and `bind` calls across `share`: zero now.

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.10; locked spec profiling-beads/10-execute.md; PATTERN.md section 9)

Takes the kit: `ScanUseCaseImpl::new`, `ScreeningPassService::new` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
- `execute.open` (`Open`)
- `execute.open.host_tables` (`OpenHostTables`)
- `execute.share` (`Share`)
- `execute.scan` (`Scan`)
- `execute.scan.demand` (`ScanDemand`)
- `execute.scan.read_parse` (`ScanReadParse`)
- `execute.scan.contents` (`ScanContents`)
- `execute.scan.fill` (`ScanFill`)
- `execute.scan.checks` (`ScanChecks`)
- `execute.scan.publish` (`ScanPublish`)
- `execute.scan.named` (`ScanNamed`)
- `execute.scan.project_tables` (`ScanProjectTables`)
- `execute.rule.frame` (`RuleFrame`)
- `execute.rule.coverage` (`RuleCoverage`)
- `execute.rule.evaluate` (`RuleEvaluate`)
- `execute.rule.carry` (`RuleCarry`)
- `execute.carry.gather` (`CarryGather`)
- `execute.rule.reachable_partials` (`RuleReachablePartials`)
- `execute.rule.covered_empty` (`RuleCoveredEmpty`)
- `execute.rule.locate` (`RuleLocate`)
- `execute.close` (`Close`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- locate one row: none: per-row
- decode a filled node cell (`file_node`): none: per-cell
- line count of the file (host relation): none: per-element

Swappable parts injected through `new`: the screening pass: contents screen, fill, checks screen, publish of `Answered` (M15).

Landing-gate lines (per-step points):
- `execute.scan` and its eight `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]

O8 (decided 29 Nov by the coordinator): build 139's printed run counters this crate keeps (see the work order's OWNS) read their clock through the kit's RunCounters slot (`run_counters().thread_cpu()`); the product and gate images compose `InstrumentsOff`, so these clock keys print 0 there and carry readings only in the measuring images (profiling.md 1.7); this crate names no clock crate (`no-local-timing`).  [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was `ryo_scheduler::GateKit` (every slot Off but RunCounters, O8); now `AllOff` in the product and every gate image, build 139's clock keys read in the measuring images (profiling.md 1.7)] [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: the product and every gate image compose `AllOff`, so these RunCounters reads answer `ThreadCpu(0.0)` and the clock keys print 0 there; their readings come from the measuring images (`*_metered` with `RYO_INSTRUMENTS=run_counters`), where the per-phase comparison with build 139 runs (profiling.md 1.7)] [changed: SIMPLER 29 Nov: owner "simplify it"]

Kit and private services (RECHECK 29 Nov: N49; PATTERN.md section 9 rule 1, "hands a clone to nothing it builds"): the five crate-private unit services (`ScanningService`, `CarryingService`, `CrossingOriginsService`, `CompletenessService`, `FileRelationsService`) take no kit; `ScanUseCaseImpl` enters every point but the screening pass's (`execute.open*`, `execute.share`, `execute.scan`, `.demand`, `.read_parse`, `.named`, `.project_tables`, `execute.rule.*`, `execute.carry.gather`, `execute.close`) around its calls into them, and `ScreeningPassService` enters `execute.scan.contents`, `.fill`, `.checks`, `.publish`. profiling-beads/10-execute.md:46-48 (each gains `pub(crate) fn new(I)` from a clone of `E::Instruments`) is not followed here; reported as a shared-file change. The `ScreeningPass` and `ScreenedFile` lines sit under PORTS (RECHECK 29 Nov: A2).
