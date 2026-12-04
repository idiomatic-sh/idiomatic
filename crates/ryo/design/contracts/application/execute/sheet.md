# application/execute

The evidence sheet for application/execute: what exists on main and on build 139, what the drafted interface keeps and
why, with every quote checked against the code. spec.md states what the crate is; api.txt is the exact interface; this
page holds the reasons. Spec bead ryo-fmx3.1.13.23.4.171.14; drafting bead ryo-fmx3.1.13.23.4.11.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). B133 = f0219b3b3 (cited
only where the
thing existed there and on neither side). Read with `git -C /workspaces/idiomatic-public-benchmark show "REV:PATH"`; no
checkout.
X = `crates/ryo/crates/executor/src`. The drafted listing is `api.txt` beside this file.

## 1. Owns

One file's scan: its prepared programs run over that file, its answers handed up once. One thing without "and"

One thing. "Run" and "hand up" are the two ends of the same per-file call, not two concepts: the answers exist only
while the
file is lent (its tree, words and fact sources die when the language's callback returns), so whoever runs the file must
also
locate and hand up its rows. What this crate does NOT own, though the tip's `visit` does all of it today: preparing and
binding
programs (domain/programs), deciding which programs can answer in a file (application/screen, called from here), what
each
operator means (domain/operators, called from here), spreading files over workers (inbound/lint and outbound/scheduler),
reading bytes and file metadata (outbound/corpus), the kept store (outbound/cache), and the cross-file phase
(application/project, which reads what this crate hands up and lends back what a file needs of the project).

## 2. On main (f4ae3bd802)

**Where.** The concept is spread over three crates, one call deep each:

- `core/src/application/file_analysis` (2,716 lines without tests, 3,315 test lines; 49 files): the per-worker visit of
  one file:
  read it, gate the rules, parse it, call the engine, decode what it answered.
- `execution/src/inbound/use_cases/execution` (187 lines without tests; 9,547 test and fixture lines in 80 files): the
  use
  case that begins a request's execution, and 75 `pub use` re-exports that make up its vocabulary (`interface.rs:5-79`).
- `execution_runtime/src/application/file_dag`: `program/request_execution` (260 lines), `program/file_session` (199),
  `fact_lookup` (220) and `file_pass` (2,099): the one per-file route, `run_file`.
- Total for the concept, without tests: about 5,681 lines (2,716 + 187 + 260 + 199 + 220 + 2,099).

**Its contract, word for word.** The use case that begins a request:

```rust
/// Main's request-wide execution use case; its begin becomes `open` per worker.
pub trait ExecutionUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:82
/// Runs a whole request over a corpus with an observer; split into `share`, `open` and `scan`.
fn execution(  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:85
/// Main's choice of counting observer; dropped, the caller counts from `ScanCounters` (decision 7).
pub enum Observing<O: ?Sized> {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:95
/// Main's implementation of the execution use case; replaced by `ScanUseCaseImpl`.
pub struct ExecutionUseCaseImpl;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:11
/// Main's constructor taking nothing; `ScanUseCaseImpl::new` takes its seven collaborators instead.
pub const fn new() -> Self {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:16
```

`execution(&self, program: &PreparedExecutionProgram, corpus: &[CorpusInput], observer: Observing<dyn ObserverPort>) ->
RequestExecution` (`interface.rs:85-90`). The handle it returns runs one file per call:

```rust
/// Main's per-request execution port; its `run_file` is this crate's `scan`.
pub trait ProgramRequestExecutionPort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:18
/// Hands the cross-file phase what files observed; application/project's now.
fn observations<'a>(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:25
/// Ends a request's execution; lint's and project's now.
fn finish(self)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:31
/// Main's per-file run, the per-file contract this crate restores as `scan`.
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:37
/// Opens the cross-file phase; application/project's now.
fn project_phase(&self) -> Result<ProjectPhase<'_>, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:49
/// Starts a request's execution once; becomes `open`, once per worker.
pub fn begin(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:123
```

`run_file(&self, input: FileRunInput<'_>, symbols: &mut Symbols, capture: CaptureContext<'_>, facts: &mut dyn
FactsWorker) ->
FileRules` (`interface.rs:37-43`): one call per file, every rule of the file in rule order, answers back as one value.
That is
the shape this draft keeps. Its types:

```rust
/// Main's per-file capture arena; the worker's store holds it now.
pub struct CaptureContext<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:42
/// Main's per-file input; replaced by `ScanFile`.
pub struct FileRunInput<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:53
/// Why a file run stopped; becomes `ScanError` and `FileRefusal`.
pub enum FileStop {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:102
/// What happens to a rule after a file run; folded into `RuleAnswer`.
pub enum RuleAfter {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:112
/// One rule's result in a file run; becomes `RuleOutcome`.
pub struct RanRule {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:133
/// How a file run ended; becomes `ScanError` or a full `FileAnswers`.
pub enum FileEnd {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:143
/// All rules' results for one file; becomes `FileAnswers`.
pub struct FileRules {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:153
/// Main's record of a partial read; becomes `PartialRead`.
pub struct Partial {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/coverage/types.rs:25
```

What `run_file` is handed for the worker's rows (main's per-worker store, the thing `Tables` replaces):

```rust
/// Main's worker-side fact store port; the store (`Tables`) and project's cross-file keep replace it.
pub trait FactsWorker: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:34
```

And the per-file driver in core, public only through its constructor:

```rust
/// Main's per-file analysis service in core; its visit becomes `scan`, its parse, gating and replay go to language, screen and cache.
pub struct FileAnalysis {  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:46
/// Builds the analysis from corpus, language, digest and memory ports; the edge builds `ScanUseCaseImpl` instead.
pub fn new(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:101
/// Visits one file in core: the per-file body `scan` takes over.
pub(crate) fn visit_file(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:117
```

`FileAnalysis::new(corpus: Arc<dyn CorpusPort>, language: Arc<dyn LanguagePort>, digest: Arc<dyn DigestPort>, memory:
Arc<dyn
MemoryPort>)` (`service.rs:101-106`).

**Public items, counted by reading the files above:** 29. `execution`: 5 (`ExecutionUseCase`, its method, `Observing`,
`ExecutionUseCaseImpl`, `new`) plus 75 re-exports; `execution_runtime`: 22 (`ProgramRequestExecutionPort` and its 4
methods,
`RequestExecution`, `ObservationArenas`, `begin`, and the 14 types of `file_session/types.rs`: `SourceLanguage`,
`SemanticSupport`, `KindSupport`, `FinishedReadiness`, `CaptureContext`, `FileRunInput`, `Partiality`, `FileStop`,
`RuleAfter`,
`EmittedRoot`, `RanRule`, `FileEnd`, `FileRules`, `FrontierCaptures`); `core`: 2 (`FileAnalysis`, `new`). `FactsWorker`
(1
trait, 5 methods) is counted with the store, not here.

**Who implements it.** `impl ProgramRequestExecutionPort for RequestExecution` and `impl ExecutionUseCase for
ExecutionUseCaseImpl`, one each:

```rust
/// Main's implementation of the per-request port.
impl ProgramRequestExecutionPort for RequestExecution {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:17
/// Main's per-file run body, which `scan` restores.
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:43
```

**Who calls it.** Product: one call site, core's evaluation step, reached per job from core's streaming:

```rust
/// Core calls the per-file run for each visited file.
let ran = visit.setting.services.run_file(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/evaluation/service.rs:112
/// Core's streaming loop visits each file of a job.
.visit_file(worker, course.visit, course.files, job);  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/streaming/service.rs:181
```

`FileAnalysis::new` is called by the command line (`cli/src/resources/query/run/composition.rs:69`), core's lint
acceptance
(`core/src/inbound/use_cases/lint/acceptance.rs:104`), two command-line test fixtures (`cli/tests/fixtures/replay/{base,
counting}.rs`), one core fixture and four core tests. Tests: `run_file` appears on 106 non-comment lines under
`execution/tests` and `execution/src/inbound/use_cases/execution/fixtures*` (by `git grep -n run_file`; one helper per
suite
wraps it).

**Proof.**

- `execution/tests/boundary_contract`: 162 files, 149 `#[test]`, in 15 groups (`combined`, `compiled_rules`,
  `completion`,
  `file_intents`, `file_run`, `mode_order`, `preflight`, `project_phase`, `publication`, `refusal_order`, `resources`,
  `scheduler`, `shared_walk`, `submission`, `union_rows`), almost all through `run_file`.
- `execution/src/inbound/use_cases/execution`: 54 `#[test]` and one acceptance scenario ("An empty request begins and
  finishes").
- `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}`: 4 `#[test]` over case tables (19
  labelled cases in `demand` and `lifetimes`); `program/{preparation, request_identity}`: 3.
- `core/src/application/file_analysis`: 13 `#[test]` (`service_test.rs` and `service_test/{capture, failure, gating,
  manifest,
  recovery, replay, resident, visit}`, `language_source/service_test.rs`).
- One divan bench on the store the call is handed: `execution_runtime/benches/performance/facts/bench.rs` ("the facts
  hex's
  adapters back to back").

**Tastemaker entries on it** (`crates/ryo/tastemaker.toml` at f4ae3bd802): line 9 (`file_dag` is its own workspace
member);
lines 18-19 (what `execution_runtime` may depend on); line 65 (`derived-view-acquisition`, owner concept
`application/file_dag/derived`); line 68
(`runtime-authority`); line 69 (`program-implementation-boundary`); line 72 (`operator-meaning-once`); lines 73-74
(`fact-reads-through-lookup` on `file_pass/**` and `fact_lookup/**`: the per-file pass reads facts only through its
lookup);
line 75 (`driver-implementers`); line 76 (`entry-traits-witnessed`, naming `execution/interface.rs` and
`request_execution/interface.rs` among seven interfaces); lines 198-201 (`nu-hex` and
`crate` for `execution_runtime` and `execution`). These long lines are cited by number only.

## 3. On the perf branch (2a207464c)

**Where.** No crate. The concept is the proof-of-concept `executor`, in about 4,700 lines across 19 files:
`X/check_session.rs:540-1654` (1,115 lines: `Bindings`, `Bound`, `bind`, `Version`, `versions`, `ReaderState`,
`HeldFile`,
`visit`) and `:146-180` (`Clock`); `X/check_session/{worker.rs 238, jobs.rs 23, file_programs.rs 134, named.rs 119,
completeness.rs 86, report_slots.rs 167, refusal.rs 140, shared.rs 84}`; `X/finish/{session.rs 671, answer.rs 356,
answer/report.rs 69, frame.rs 70, known.rs 293, emptyprop.rs 297, fill_len.rs 34, lazy_view.rs 47}`;
`X/reader_run/packet.rs`
(689); `X/host_columns.rs` (37). (Line counts include a few inline test modules.)

**The interface actually called.** One function of 17 parameters and 790 lines, entered once per worker shard and
looping over
files inside:

```rust
/// Build 139's 790-line, 17-parameter driver: its set-up becomes `open`, its file body `scan`.
pub fn visit<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:864
/// A shard's reader state on build 139; becomes the per-worker `ScanScratch`.
pub struct ReaderState {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:844
/// A held file on build 139; part of the scratch now.
pub struct HeldFile {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:851
/// Build 139's per-file counters and timings (27 fields); its counts become `ScanCounters`, its timings the kit's.
pub struct Clock {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:146
/// One source file to visit on build 139; becomes `ScanFile`, the selection lint's.
pub struct Source {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:180
```

What one `visit` does, by line range (read at the tip):

- once per shard (`:883-990`): interns the reader's words into the worker's `Run`, merges the screens, then for every
  binding
  calls `host(binding, &mut run)`, the requirement cache, `BoundRequirements::bind` (interning through `run.sym`),
  `bind`, and
  `merged.add`; then one shared plan and one evaluator for the shard:

```rust
/// Build 139 merges the shard's screens for its `needed` bindings at set-up; `scan` calls `prepare_screens` at the worker's first file of the language.
let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
/// Build 139 binds clause words into the run dictionary; the screen's preparation does it in the worker's dictionary.
let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
/// Build 139 binds each needed program per shard; `scan` calls `Bind::bind` once per worker and language, at its first file, over the job's rules (M8).
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
/// Build 139 finishes the shard's merged reader plan; `Bind::bind` merges it once per worker and language.
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
/// Build 139 makes the executor over that plan per reader visit; the operators' run over the language's own `FileBuffers` takes its place.
let mut exec = Exec::new(&plan);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990
/// Build 139's binding of one program to a reader and its host tables; domain/programs' `Bind::bind` now.
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
/// One bound program on build 139 (19 public fields); `BoundPrograms` now.
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
/// All bindings of a shard; `BoundPrograms` per worker now.
pub struct Bindings<'p> { index: Vec<usize>, entries: Vec<Result<Bound<'p>>> }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:550
/// The shared reader plan of a shard; plan's and programs' now.
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
/// Finishes that plan with its supplied tables; done once per worker and language, at its first file.
pub fn finish(mut self) -> (Rc<Plan>, rustc_hash::FxHashMap<String, Rc<Table>>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:75
```

- per path group (`:996-1006`): reads the bytes itself, with `std::fs::read`, one read per inode and content:

```rust
/// Reads file versions from disk inside the engine; outbound/corpus does it now.
pub fn versions<'s>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:726
/// One read file version on build 139; the corpus's `FileVersion` now.
pub struct Version<'s> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:707
/// Why a read failed, missing told from unreadable; the corpus's `CorpusError` now.
pub struct ReadFailed {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:718
```

- per file version (`:1009-1645`): computes the file's demand, builds the parse request, opens the language's numbered
  reader
  once per worker and asks it to lend the file; everything else runs inside the language's callback, because the tree
  lives
  only there:

```rust
/// The callback the language calls once per file with the lent file; `scan` runs inside it.
let mut consume = |loan: Option<(l::NumberedFile<'_>, &mut l::Symbols)>| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1095
/// Opens the language's numbered reader on its first file; `scan` keeps doing so.
let reader = numbered_reader.get_or_insert_with(|| supplier.open());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1618
/// Asks the language to lend one file: one provider call per file (row 24).
reader.visit(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621
/// Checks the language lent a file version once; `ScanError::NotDelivered` covers the other case.
assert!(!called, "a file version was supplied twice");  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1628
```

  Inside: the content screen (`:1175`), fill of the facts the surviving programs read (`:1223`, `packet.index` `:1275`),
  the
  bound-proof screen (`:1286`) which may answer a rule outright (`:1305`), named tables (`:1321-1361`), the line-count
  host
  table (`:1375-1390`), project-layout tables (`:1392-1430`), then per active rule either a closed contribution into the
  cross-file `World` or a file-only evaluation:

```rust
/// The contents pass before the fill; the screening pass calls screen's `contents`.
&& contents.excludes(b.test, &b.requirements, |out| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175
/// Fills the relations the rules read, on first use; through `FileBuffers::write_filled` now.
let filled = packet.fill_numbered(supplier, &missing, fact_words.as_deref_mut().expect("file word dictionary"));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1223
/// The checks pass after the fill; the screening pass calls screen's `checks`.
screen.exclude(&positions, &mut active, &mut bound, &mut run, tree, provider.projects_words.then_some(provider.text.as_slice()), &distinct, &held.literals, patterns, &mut held.proof_atoms,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1286
/// Makes a file version's columns once; one frame per file version (row 22).
let version = version.get_or_init(|| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1544
/// Builds the step frame every rule of the file shares.
let make_frame = || finish::session::frame(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1547
/// Sends a cut rule's crossing rows to the cross-file world; `CrossFileSink::rows` now, packed here.
let value = shared.as_mut().expect("project output was bound").contribute(b, &mut exec, current, &mut run, id.0, &mut facts_view, cut,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1563
/// Runs one rule's emitted root over the frame; `Run::run` per emitted root now.
let value = finish::session::pair(&mut exec, current, &mut run, &mut facts_view, b.plan, binding, &b.slots, &local_coverage);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1590
/// Records that a file gives a crossing no rows; `CutFrontier::Empty` of `CrossFileSink::frontier` now.
world.insert_empty(slot, &source.path, b, &mut run, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1526
/// Builds the frame of one file for every rule.
pub fn frame<'a, 't>(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:398
/// Evaluates one rule on one file.
pub fn pair(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:412
/// Answers a covered rule empty without running it.
pub fn covered_empty(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:447
/// Collects the partial reads that reach a rule's answer; they travel in `PartialRead`.
pub fn reachable_partials(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:457
/// Writes a certified answer's rows; the publish of `Answered`, kept here.
pub fn publish_locations(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:546
```

- answers go into slots, per (request, file) pair, located with the lent tree:

```rust
/// Puts an answer into lint's slot; the slots are lint's now.
pub fn set(&mut self, slot: usize, answer: Answer) {  @2a207464c:crates/ryo/crates/executor/src/check_session/report_slots.rs:67
/// Places a finding on a line and column while the tree is lent; `ryo_tree::Locate` now.
pub fn locate(&mut self, path: &str, tree: Option<&crate::languages::NodeTable>, bytes: &[u8], coordinates: &mut crate::languages::contract::FindingCoordinates) -> Result<(), crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:199
/// Build 139's per-rule report with its rows; `RuleAnswer` now.
pub struct Reported {  @2a207464c:crates/ryo/crates/executor/src/finish/answer/report.rs:6
/// One packed answer row with its shared layout, words and place; the store's `AnswerRows` holds these (M1).
pub struct Row {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:101
/// The shared answer dictionary behind a lock; the store's answer rows and symbols' kept dictionary replace it.
pub struct Words {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:18
```

- failures, per slot, as one enum that mixes load-time and run-time causes:

```rust
/// Build 139's refusal enum; split into load-time `RuleRefusal` (programs) and `FileRefusal` here.
pub enum Refusal {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:7
/// A provider breaking its contract; moved unchanged as `ProviderFault`.
pub enum ProviderFault {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:77
/// A first-use fill that did not complete; `FileRefusal::IncompleteFill` now.
answers.set(slot, Err("a relation filled on first use was not a complete answer".into()));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1607
/// The language did not deliver exactly one file; `ScanError::NotDelivered` now.
|| "provider did not deliver exactly one numbered file".to_owned(), |e| e.to_string());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1642
```

- fill on first use: the file's lazy fact reader is the executor's own `Provider` implementation:

```rust
/// The per-file lazy fill; behind `FileInputs` now.
pub struct Lazy<'a, 'd> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:35
/// The file's fact packet; execute's private per-file fill.
pub struct Packet {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:153
/// The provider the steps read facts through; this crate's private `PlanInputs` now.
impl finish::Provider for View<'_, '_, '_> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:471
```

- I/O inside the engine, besides `versions`: the executable bit is a `std::fs::metadata` per file:

```rust
/// Stats a file's permission inside the engine; the corpus's `FileVersion` carries it now.
pub fn executable(path: &Path) -> std::io::Result<bool> {  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:14
/// Builds a file's full path from the run's paths; `ScanInputs.paths` serves it now.
let path = format!("{}/{}", run.root_dir, run.paths[file]);  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:28
```

**Callers.** One chain: the SDK's `execute_round` -> `Batch::epoch_with_store` / `epoch` -> `read_pending` -> `dispatch`
->
`visit` (twice in `dispatch`: inline for one shard, through `jobs::run` for many):

```rust
/// The SDK's entry that runs a lint epoch; lint's now.
pub(crate) fn execute_round(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:37
/// The SDK runs an epoch with the store; lint composes the scan now.
self.batch.epoch_with_store(&self.languages, &mut self.state, Some(store));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:392
/// The batch runs one epoch; lint's.
pub fn epoch_with_store<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:475
/// Reads the pending file versions; lint and corpus now.
pub fn read_pending<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:561
/// The batch spreads the shards over workers; lint and the scheduler now.
session::worker::dispatch(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:604
/// Spreads shards over workers (21 parameters); sharding is lint's, the run the scheduler's.
pub fn dispatch<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:55
/// A shard calls the driver; each worker calls `open`, `scan` and `close` now.
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:85
/// The other shard path calls the driver too.
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:149
/// Runs the shards on the job pool; the scheduler's `SchedulerPort::run` now.
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
/// Splits the pool budget over workers; the store's constructor now.
let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
/// Hands the shards' cross-file rows to the world; project's `receive` now.
world.receive(transfers, sources);  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:236
/// Build 139's job runner; the scheduler's now.
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
```

Files per crate that reach the concept: executor 3 (`replay/batch.rs`, `worker.rs`, `replay.rs:225` for the command
line's
replay), sdk 1 (`session/entry.rs`). The SDK also reads the shard's counters to emit the event the benchmarks read:

```rust
/// The SDK emits the node counters event; lint emits it from `ScanCounters` now.
tracing::event!(name: "run", target: "ryo::node_counters", tracing::Level::INFO, runs = runs, nodes = nodes);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:405
```

**Public items:** about 205 `pub` item declarations in the 19 files (192 in the 18 helper files by
`grep -c -E '^\s*pub (struct|enum|trait|type|fn|const|static|mod|use) '`, 12 in `check_session.rs:540-1654`, `Clock`
with 27
public fields). Every one is public only because the executor is one crate with no internal seams.

**Proof.** 13 `#[test]` touch the concept: `refusal_test.rs` 5 (provider faults), `reader_run/packet.rs` 4 (the file's
fill),
`finish/session.rs` 2, `finish/answer.rs` 1 (`closed_span_after_an_unlocated_node_places_the_finding`),
`file_programs.rs` 1.
No test calls `visit` or `dispatch`; the per-file route is proved only end to end, by the twelve workloads of
`build/ports/short-check.sh` (evidence repository) and the SDK's tests. No acceptance scenario.

**Tastemaker entries** (`crates/ryo/tastemaker.toml` at 2a207464c): line 105 (`crate-executor`, the executor "keeps its
own,
narrower lint table"); lines 31-32 (what `executor` may depend on); no `nu-hex-executor` entry. Line 71
(`entry-traits-witnessed`) still names `crates/execution/src/inbound/use_cases/execution/interface.rs` and
`crates/execution/tests/boundary_contract/submission/witness/fixtures.rs`, which do not exist at the tip (`git ls-tree`
of
`crates/ryo/crates/execution/src` lists only `metadata` under `inbound/use_cases`): a stale entry.

## 4. What changed between them

- **Removed:** main's whole route. `execution_runtime` (`file_dag`, the facts, observer and operators ports) and
  `execution`'s
  use case went in `861c7de10e` ("the old executor goes"); core's engine arms in `ff4533b99a`; build 133's
  `engine` crate with `ScanUseCase` in `fc94354b0c`. With them went 149 boundary-contract tests, 54 use-case tests, 13
  file-analysis tests, 7 file-pass and program tests, the facts bench, and 133's 22 scan scenarios (section 6).
- **Added:** the executor's per-shard driver. It arrived by rename (`f2869d1f74`, "move the vector executor to
  crates/ryo/crates/executor/src") from benchmark code; 34 commits touch `check_session.rs` since, and `git log
  --follow`
  counts 166 on it in all, so most of the gains it carries were made before the rename, under
  `crates/ryo/crates/engine/benches/vec`.
- **Changed, and measured:** one shared plan per reader with step results reused per file version (`5aee5787c1`;
  64.064 -> 52.952 CPU-s); reader state released at delivery, the keep switch and parse cache removed (`887a8531e7`;
  engine CPU 19.00 -> 16.61 s); fill on first use (`4b6cf1c93b`); typed packed answers (`a28abaab18`; peak
  1,845 -> 1,510 MiB); the pack lowered once per request (`28017029a9`). And the loss: joining three drivers
  with the most general as base (perf-gains row 6: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms).
- **Lost that should not have been:**
  1. A per-file contract. Main had `run_file`, 133 had `scan`; the tip has none, so the screen, the fill, the cross-file
     hand-off, the store and the corpus are all reached from inside one function (`visit` takes `World`, `Run`, slots,
     and
     calls `std::fs`).
  2. Its proof: 149 + 54 + 13 + 7 tests and 22 scenarios (section 6) against 13 today.
  3. A frozen prepared set: 133's `EnginePort::state_for(&Programs)` built a worker's scratch from shared programs; the
     tip
     binds every program again in every shard (`:952-986`). Measured cost in perf-gains row 13: prep 1.637 s against
     0.351 s.
  4. I/O out of the engine: main read bytes through `CorpusPort` (in `FileAnalysis`); the tip reads them in `versions`
     and
     stats files in `host_columns`.

## 5. The drafted public interface (explains every line of api.txt)

The listing has 132 public lines (85 USE CASES, 30 PORTS, 17 FACTORIES) plus the private lines under NO LONGER PUBLIC,
against 29 public items on main (plus 75 re-exports) and about 205 on build 139. It uses the names of domain/programs
(`Programs`, `BoundPrograms`, `Bind`, `RuleRefusal`, `LinkedLanguage`), domain/operators (`RuleOrdinal`, `Run`,
`StepCount`, `HostedNumber`, `OperatorFault`), application/screen (`ScreenUseCase`, `PrepareScreensUseCase`,
`ScreenFile`, `ScreenLanguage`) and application/project, which implements this crate's `CrossFileSink` and
`ProjectTables`.

### 5a. The claim it starts from, checked

The plan's first draft sketched `ScanUseCase::scan(&self, programs, enabled, file: FileFacts<'_>, scratch, out) ->
Result<ScanCounters, ScanError>` and `FileAnswers<S> { rows, carried, notices }`, with the screen, the run and the store
handed in. Checked against the code:

- **Right:** one crossing per file; answers as one value per file, not 133's per-row callback; generic over the store;
  the
  screen and the run handed in. 133's names are real:

```rust
/// Build 133's scan use case: the name and bounds this crate keeps.
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
/// Build 133's per-file scan call, the shape `scan` restores.
fn scan(  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:32
/// Build 133's per-row callback; replaced by one `FileAnswers` per file.
pub trait FoundRows {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:30
/// Build 133's scan scratch; the name `ScanScratch` is kept, made by `open`.
pub struct ScanScratch(pub(crate) ScratchEngine);  @f0219b3b3:crates/ryo/crates/engine/src/domain/scratch/types.rs:41
/// Builds a worker's scratch from shared programs; the ancestor of `open`.
fn state_for(&self, programs: &Programs) -> ScanScratch;  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:56
```

- **`FileFacts` is not what a language hands the engine on build 139.** The language crate adapts every walk into the
  numbered visit before the engine sees it (`walk/numbered.rs:1`), and the executor never names `ryo_language`'s
  `FileFacts` (its own `fact_view::FileFacts` is a different trait, `finish/fact_view.rs:172`). The live hand-off is the
  numbered lend: the engine opens the language's reader once per worker and the language calls back once per file with a
  `NumberedFile` that lives only for that callback:

```rust
/// The language's per-file facts; not what the engine is handed on build 139, so `scan` does the lend itself.
pub struct FileFacts<'f> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:35
/// The adapter turning every language's walk into the numbered visit the engine consumes.
//! The one adapter from a language's walk to the numbered visit the one-path driver consumes: every language that implements  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:1
/// The executor's own trait of the same name, a different thing from the language's facts.
pub trait FileFacts {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:172
/// The lent file the language hands the engine per file; lives only for the callback.
pub struct NumberedFile<'a> {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:53
/// A language's numbered visit, opened once per worker.
pub trait NumberedVisit: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:139
/// Opens the language's numbered reader.
fn open(&self) -> Box<dyn NumberedReader + '_>;  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:151
/// Lends one file to the callback; `scan` calls it once per file.
fn visit(&mut self, request: super::types::ParseRequest<'_>,  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:161
```

  So `scan` takes the file's identity and bytes and does the lend itself (decision 1).

- **Programs, screens and languages are per worker, not per file**: each language is bound at the worker's first file of
  it, over the job's rules `open` keeps (decisions 2, 23).
- **The cross-file hand-over is declared here**: `application` is ordered `screen < execute < project`, so this crate
  declares `CrossFileSink<S>` and project implements it.
- **133's `WorkNotice`** has no code on main or build 139, so it is not drafted (decision 10).

### 5b. The calls: `share`, `open`, `scan`, `close`

```rust
/// Scans one file version, so a request's rules run over each file once and its answers are handed up once.
pub trait ScanUseCase: ScanWorkers + Send + Sync {
    /// Screens, fills, runs and answers one file; what crosses files goes to `cross_file` in the same read.
    fn scan<X: CrossFileSink<Self::Store>>(&self, file: ScanFile<'_>, scratch: &mut ScanScratch<'_, Self::Store>, findings: &mut FileAnswers<Self::Store>, cross_file: &mut X) -> Result<ScanCounters, ScanError>;
}
/// The worker handle, so set-up happens once per call and once per worker, never per file.
pub trait ScanWorkers {
    /// The worker's store type, fixed by the injected factory.
    type Store: Tables;
    /// What every worker of one call reads.
    type Shared<'p>: Sync;
    /// Takes the request's inputs once per call; binds nothing.
    fn share<'p>(&self, inputs: ScanInputs<'p>) -> Self::Shared<'p>;
    /// Opens one worker on its thread for one job, keeping the job's rules, and returns its scratch.
    fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: WorkerShare, rules: JobRules<'s>) -> ScanScratch<'s, Self::Store>;
}
```

- `share` takes the request's inputs once per call, before lint spreads the jobs; it binds nothing
  (`ScanUseCaseImpl<E>::Shared<'p> = ScanInputs<'p>`). It is the seam for a later frozen set (row 13, levers.md L7):
  `Shared` can then hold the bound programs, the screens and a frozen call-level dictionary with no listing line
  changed.
- `open` is 133's `state_for`, once per worker and job on its thread (a worker has one dictionary, its host buffers and,
  per language it scans, one `BoundPrograms` and one `FileBuffers`, decision 22). As build 139's visit set-up
  (`check_session.rs:883-991`; M12), it: keeps the job's rules (`JobRules`, build 139's `needed`, `:898-906`, which lint
  computes from the files it gave the job; decision 23); makes the host buffers from the injected factory
  (`FileBuffers::open(&stores, share)`, the store from `E::Stores::worker(share)`); seeds the
  worker's dictionary (`Dictionary::seeded(programs.symbols())`, M12); clones the injected `Locate` into the scratch
  (decision 19); makes each request's host tables (section 5r); makes one reused `ryo_tree::FileTree`. It binds no
  language.
- On the worker's first file of a language (decision 2; M8, M14), `scan` binds through `E::Bind` for that language
  (`BindLanguage::Claimed(linked)`), or for the unclaimed set (`BindLanguage::Unclaimed`), over the job's rules
  (`BindRequest.rules` = `JobRules.0`; build 139 binds only the `needed` bindings, `:952-953`), interning into the
  worker's dictionary, and keeps the `BoundPrograms` (its merged reader plan) in the scratch beside a `FileBuffers` of
  that language's own (build 139's fresh `Exec::new(&plan)` per reader visit, `:990`; decision 22); prepares that
  language's screens with `prepare_screens(programs, requirements, &bound, ScreenTarget::Claimed(&language.screen), &mut
  dictionary)` (or `ScreenTarget::Unclaimed`); renders each `BoundPrograms::reads` refusal once into a `BindingRefusal`;
  and makes the prepared shapes of each rule's answer. Build 139 binds per shard only for a reader that has files
  (replay/batch.rs:599-606) and only the bindings its files select (`check_session.rs:898-906`). Each language's
  numbered reader is opened on its first file (`:1618`). The scratch is not `Send` (each language's `Box<dyn
  NumberedReader>`, the thread's store).
- `scan` is one file, start to end: work out what the enabled rules read (the worker's `BoundPrograms::reads` for the
  file's language; a refused binding answers `FileRefusal::Unbound`) and the screen's `Screens::asked_first`, once per
  rule selection (`EnabledRules.selection`; build 139's `FileDemand` in `demands` keyed by `jobs.common_id()`,
  `:917-931`, `:1048-1053`; decision 24); ask the language to lend the file once (notes asked when `ScanFile.project` is
  `Wanted` or a rule reads a project relation in the file); inside the lend run the injected `ScreeningPass` with the
  lend (`FileLend::Lent`, or `NotLent` for an unclaimed or unread file; decision 17: screen's `contents`, the fill,
  screen's `checks`, the publish of `Answered`: M15); fill up front, between the screens, what build 139 fills up front
  (every demanded relation when `FactSource::fills_are_complete` answers `Incomplete`; else the screen's `asked_first`,
  the relations the language's `WalkEngine::coverage` answers `Absent` and the node tables, `:1209-1219`; a partial read
  it records keeps a rule from being certified, `:1231-1243`, `:1301`; decision 25) and every other relation on its
  first read; run each surviving rule's emitted root (`BoundPrograms::emit(rule).node`) through `Run::run` over the
  language's `FileBuffers`; turn an `Answered` verdict's located nodes into rows (build 139's `publish_locations`); read
  project-layout tables through `ProjectTables`; locate rows while the tree is lent; write `findings`, and send what
  crosses to `cross_file` during the same lend. The language fill, `named` and `render` are handed the visit's
  `NumberedFile.fact_words` (build 139's `fact_words`, `check_session.rs:1223`); every fill is whole (build 139's
  `packet.rs:210`, `:251`); the operators' `FileResources.words` stay the worker's. The language's per-file `Symbols`
  are cleared per file (`:1617`). `FileBuffers::ended` once per file; after a rule's fault in a file the language's
  buffers end the request (`FileBuffers::request_ended`, build 139's `release_request`, `:1579`, `:1596`; ledger L25).
  One `Locate` per worker, `next_file` per file (`:1432`; ledger L14). The language's `PlanInputs` answers the rows of a
  base given to a rule (`GivenBase.alias`, one per distinct host table and per layout part, made by programs'
  `Bind::bind`) from the table that alias names (shared.rs:30, project.rs:124-130; ledger L76).
- `close` ends the worker on its thread, so its tables are released into the pool of the worker that made them (row 37).

### 5c. What `share` and `scan` take

- `ScanInputs<'p> { programs, requirements, rules, languages, paths, hosted }`. `programs: &Programs` is domain/programs'
  loaded set; `requirements: &ScreenRequirements` the screens' requirement cache lint keeps beside that `Programs`, handed
  unchanged to `prepare_screens` (build 139's cache on `Program`, check_session.rs:63-65, :134-142; R-SCR-1);
  `rules` every rule of the call, the set each job's `JobRules` and each file's `EnabledRules` draw from (no worker
  binds over it); `languages: &[ScanLanguage { connection, linked, screen }]` every linked
  language in the load's order (`languages[n]` is `LanguageNumber` n): its connection, programs' `LinkedLanguage` for
  `BindLanguage::Claimed`, and the `ScreenLanguage` screen prepares from; `paths[f]` is the path of the run's `FileId`
  f,
  which a kernel reads for a `File` cell through `Resources::path` (build 139's shared `run.paths`,
  `host_columns.rs:28`);
  `hosted` each request's `HostTables`. They replace `visit`'s parameters `parser`, `reader_id`, `programs`,
  `program_of`,
  `contracts`, `cut_of` and its `state.screens`.
- `ScanFile<'f> { file, path, language, read, rules, naming, observe, project_tables, project }`, per file, because one
  worker may scan files of several requests and languages. `language: FileLanguage` is
  `Claimed(ryo_language::LanguageNumber)` (one definition: build 139's `values::stored_facts::LanguageNumber`, a
  language's place among the linked ones) or `Unclaimed` (build 139's `Source.reader`). `project: ProjectNotes` is
  `Wanted { manifest: ManifestRole }` or `Unwanted` (decision 18): build 139 asks the notes and sends the file's
  `Contribution` when the file has project slots not yet given, and its manifest text when its name is in `manifests`
  (`check_session.rs:1075-1092`, `:1115-1124`); lint decides both per file. `file: FileId` and `path: SourcePath` are
  the run's number and the path a rule reads. `read: Result<&FileVersion, &CorpusError>` is the corpus's file version
  (bytes, content key, stamp and the executable permission) or why it could not be read ("missing" told apart from
  "unreadable", build 139's `ReadFailed { reason, missing }`); a failed read is still scanned as a host-only file
  (`:761-769`), each relation it reads but the host's own read in part with the read's cause: the host's text for
  `Missing` and `Unreadable` (build 139's `ReadFailed.reason`, `:768`, `:834`), "`<path>` changed while it was read" for
  `Unstable` and "`<path>` is <size> bytes, more than the four-byte offsets of the engine can name" for `TooLarge`
  (build 139's corpus errors, core/outbound/corpus/errors.rs:15, :21). `rules: EnabledRules { selection, rules }` are
  the rules that apply to this file under their selection's number (`SelectionNumber`, numbered by lint; decision 24),
  each with `syntax: SyntaxGate` (build 139's `Program.accepted_only`), `rows: RowKeeping` (build 139's `every_row`:
  without it `query run` loses rows that share a rule, subject and key) and `request: RequestPlace` (one scan serves
  every request listing the file; `PlanInputs::hosted` reads that request's host tables):

```rust
/// Whether a rule keeps every emitted row; `EnabledRule.rows: RowKeeping` now.
pub every_row: bool,  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:44
/// Keeps every row or one per key; the row keeping `scan` applies.
if table.n == 1 || every_row { rows.push(row); } else { keep_finding(&mut seen, row); }  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:534
```

  `naming: LanguageNaming` says whether the request named the language or it was detected from the path: build 139's
  `reader.explicit(source.reader.is_some())` (`:1620`).
  `observe: &dyn FileProject` (inbound/lint implements it, privately) is the root's repository view the language may
  consult while the file is lent (build 139's
  `source.environment`); always handed, and a language that reads no repository state never calls it (build 139 leaves
  it
  out only for a file whose language does not `uses_project`, `source.rs:66`; every request is given an authority).
  `project_tables: &dyn ProjectTables` is the request's project population, lent per file (decision 3), asked only for a
  rule whose input is `InputSource::Project` (build 139's `has_layout` and `bound.layout` test):

```rust
/// Build 139 reads project-layout tables only for a rule that has a layout; `ProjectTables` is asked only then.
if has_layout {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1392
/// Decides whether a file's language reads the repository; `observe` is handed always and called only then.
pub fn takes_environment<L: Source>(languages: &[L], reader: Option<&str>, path: &str) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/source.rs:66
/// Every request is given a repository authority, so `observe` is never missing.
repository: Some(authority.clone()),  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:691
```

  Nothing is an `Option` (owner: "optional is moronic"): every part is always handed and called only when needed.

### 5d. What `scan` hands up

`FileAnswers<S> { rules }`, one per file, reused across files (`clear`), and the `CrossFileSink` handed to `scan`:

- `rules: Vec<RuleOutcome<S>>`: per enabled rule, `Rows { rows: S::Answers, words, partial }` (the store's packed answer
  rows,
  written once per rule per file through `FileBuffers::write_answers(&prepared, rows) -> S::AnswerWriter`, each typed
  row written once as build 139's `typed` builds `Row { layout, words, place }`
  per
  kept row, M1), `Empty { partial }` (most rule runs answer nothing), `Refused(FileRefusal)` or `SyntaxRejected` (a
  rule that needs accepted syntax on a rejected file: build 139's `rejected_syntax`, `report.rs:13`,
  `check_session.rs:1161-1168`, which lint turns into `Skipped { reason: SyntaxRejected }`). `partial:
  Vec<PartialRead>` is build 139's per-answer "unknowns" (lint words each with `unknown_message`, which moves to lint).
  Outcome i answers `ScanFile.rules.rules[i]`; `scan` appends. The answer rows' columns are the emit's
  (`PreparedProgram::shape(emit.node)`) followed by two `CellKind::Number` columns, the finding's line and column (build
  139's `Row.place`), written with `gather` over the emit node's rows and one `TableWrite::column` per place column,
  reading through column cursors, never `cell` per cell (the table spike's lesson, the table spike F8/F9):

```rust
/// A finding's line and column on the answer row; two place columns of the answer rows now.
pub place: (u32, u32),  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:104
```

- `CrossFileSink<S> { rows, frontier, notes, manifest }`, implemented by project's per-worker hand-over; the hand-over
  key is stated once here (decision 15). `rows(file, block, S::Packed)`: one carried table packed by this crate
  (`FileBuffers::pack`, build 139's `World::carry`, M3), numbered by `CarriedBlock` within this file's hand-over; equal
  crossings of several cut rules (one `CrossingOutput`, numbered by this crate's moved `Registry::identify`; decision
  27) share one block, as build 139 shares one `Rc<Block>` through its `produced` and `carried_bases` maps; only the
  columns the plan's cut says cross. `frontier(file, rule, request, part)`: once per enabled cut rule, keyed by
  `RuleOrdinal` and `RequestPlace` (build 139's slot, `world.frontiers.insert(slot, ..)`, `frontier.rs:182`):
  `CutFrontier::Rows { inputs, partial }` names one `CarriedInput` per crossing of the rule's cut, in plan's
  `Cut.crossing` order (`Empty` for an input absent for this file, build 139's empty block); `Empty { partial }` is
  `world.insert_empty`; `SyntaxRejected` and `Refused` are the slot's answer, which build 139's cross-file phase reads
  (`closed_workers.rs:112-114`); `partial` holds the partial reads that matter (the `world.unavailable` writes and the
  unknowns). `notes(file, language, notes)`: the notes the claiming language wrote, sent when `ScanFile.project` is
  `Wanted`, even when no rule runs on the file; `manifest(file, text)`: the file is a wanted manifest (both build 139's
  `project::Contribution { reader, notes, manifest }`, `project.rs:277`). A file with nothing crossing and nothing
  wanted calls none of them.

```rust
/// Each cut rule's part of a file, keyed by its answer slot; `CrossFileSink::frontier` keyed by rule and request now.
world.frontiers.insert(slot, frontier);  @2a207464c:crates/ryo/crates/executor/src/check_session/frontier.rs:182
```

- Answer words (decisions 20, 30; store decision 9): this crate types each kept row through its one public publish,
  `AnswerTable::publish` (build 139's `publish_table`), which project's cross-file run calls too, with an
  `AnswerWords::new()` per run (build 139's `typed`, `Layout`,
  answer.rs:1-58, :268-340), numbering its Symbol and path cells into the worker's `AnswerWords` (build 139's
  `Arc<RwLock<Words>>`: only the texts and paths a kept row names), and hands that `AnswerWords` beside each
  `RuleAnswer::Rows`; `typed` writes each row straight into the packed answer rows through the store's
  `AnswerWriter` (`Tables::write_answers`, no second copy); lint decodes through
  `AnswerWords::read`, one read lock per decoding loop, as build 139's `render_chunk` holds one guard per dictionary
  (sdk `entry.rs:826-833`). `ScanScratch::symbols` lends the worker's dictionary to project's `receive`. No call
  lends the store.
- A partial read names `PartialRelation::Catalog(Relation)` or `PartialRelation::Named(RelationName)` (decision 21):
  build 139 adds a named relation's raw reason to the rule's unknowns (`check_session.rs:1514-1523`) and a catalog
  relation's through `unknown_message` (lint's now).

### 5e. The ports and the failures

- `ProjectTables::file_tables(file, notes, language, wanted, dictionary, fills)`: the project relations a file's rules
  read, restricted to that file, read with the file's project notes (`notes: &Bytes`, the bytes the scan also sends to
  `CrossFileSink::notes`, empty when the language writes none, as build 139's `layout.read_file(..,
  notes.unwrap_or(&none))`,
  `check_session.rs:1403`), written into the lent store writers (`scan` prepares one per wanted relation and finishes
  each
  into the file's table), named by the catalog's `Relation`. It is build 139's `Layout::read_file` then `Layout::slice`
  (`project.rs:196`, `:159`), which `visit` reaches directly (`:1392-1428`); project implements it (decision 3).

```rust
/// Cuts a project's tables down to one file; `ProjectTables::file_tables` now (project implements it).
pub fn slice(&self, run: &mut finish::Run, aliases: &[(l::Relation, String)], path: &str, file: l::FileId, read: Option<&FileRead>) -> Vec<(String, Rc<Table>)> {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:159
/// Reads a file's project notes into the layout; part of `file_tables` now.
pub fn read_file<L: super::FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:196
```

- `HostTables { shapes, fill }`: section 5r.
- `FileRefusal` is one rule's failure in one file, in eight variants: `Operator(OperatorFault)`, `Provider`, `Relation`,
  `IncompleteFill`, `OverBudget`, `Unbound(BindingRefusal)`, `Project(ProjectRefusal)` and `Table(TableError)`.
  `Project` carries a project read's failure text, which build 139 answers to every rule of the file ("<path> is not in
  the project inventory", the language's project error, "unrequested project relation <name>": project.rs:219, :220,
  :233; check_session.rs:1416-1420; decision 26). `Table` is the store's refusal where this crate calls it, never an
  `unwrap`: a fill's `filled` refuses every enabled rule of the file (build 139's `fill_numbered` error,
  `check_session.rs:1223-1229`; a fill on first use answers `IncompleteFill`, `:1605-1610`); a carried block's `pack`
  refuses the cut rule (`World::carry`'s `?` in `contribute`, `frontier.rs:151`); a population read refuses the rule
  that reads it; `typed` refuses its rule. `Unbound` is a binding refusal (programs' `BoundPrograms::reads`), answered
  in every file of that binding with the refusal's sentence, as build 139 answers each slot of a refused binding
  (`check_session.rs:1041`, `:1054-1056`); programs' `RuleRefusal` is not `Clone`, so its `Display` is rendered once per
  worker into `BindingRefusal` (decision 16). `OverBudget` is the cross-file refusal project answers through
  `RuleAnswer::Refused` (main's `CrossFileError::Budget`, project decision 5); a withheld input answers
  `RuleAnswer::Empty` with its partials, as build 139 (ledger L40). It is build 139's `Refusal` minus
  `MissingParameter`, `UnknownKind`, `UnknownRelation` (decided when rules load: domain/programs' `RuleRefusal`) and
  minus `Other(String)` (typed here, or the operators' `OperatorFault`). `ProviderFault` is build 139's four variants.
  `Relation.relation` is a `RelationName`: the refused relation is a named (declared) one, keyed by its schema's name:

```rust
/// Records a named relation's error by its schema name; `FileRefusal::Relation` keyed by `RelationName`.
Err(error) => { named_errors.insert(schema.name, error.into()); }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1354
```

- `ScanError { NotDelivered, Walk(WalkError), ProjectTables(FileRefusal) }`: what stops the whole file; every enabled
  rule of the file is then answered with it by the caller, as build 139 does (`:1640-1644`, `:1416-1420`). 133's
  `ScanError` variants were one rule's faults; they are `FileRefusal` here.

```rust
/// Build 133's scan error, whose variants were one rule's faults; `FileRefusal` here.
pub enum ScanError {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/errors.rs:22
/// The reason text of a partial read; moved unchanged.
pub struct PartialCause(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:8
/// A relation read in part; becomes `PartialRead`.
pub struct ReadInPart {  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:44
```

- `ScanCounters`: build 139's per-file `Clock` counts without its timings: `files_lent` (1 when the language lent the
  file, build 139's `Clock.files`, `check_session.rs:1114`, printed in the SDK's counts, `entry.rs:351`), six
  `RuleCount`s (`productive` and
  `empty` count every answered rule, the ones the screen answered too, `check_session.rs:1536-1538`), `step_runs` and
  `nodes_made` (operators' `StepCount`, read from `FileBuffers::counts` before `ended()`, what lint sums into the
  `ryo::node_counters` event; `nodes_made` is the nodes made for the first time in this worker during the file, as
  build 139's `exec.made` is kept across a visit's files and counted once after them, `:1652`),
  `distinct_pairs` (build 139's `exact_inputs[0]`, the pairs the checks screen judged, printed under that name,
  `entry.rs:338`), `literal_positions`, `visit_projects`. `ScanScratch::open_counters` gives the per-worker
  `requirement_bindings` and `requirement_programs`. No engine code reads a clock: build 139's clock keys (`Clock`'s
  `read_parse`, `screen`, `evaluate`, `bound_proofs`) are filled only by the injected run-counters adapter
  (`InstrumentsRunCountersAdapter`) at this crate's points; default and gate builds compose `InstrumentsOff`, so they
  print
  0 there; ryo-profile and the metered images carry real readings. No `cpu-time` dependency.

```rust
/// Build 133's per-file counters; `ScanCounters` keeps the name.
pub struct ScanCounters {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:172
```

### 5f. How it is built

`ScanUseCaseImpl::<E: ScanEnv>::new(pass, run, stores, bind, prepare, locate, kit)`: seven collaborators, one
environment
(form B), every one a generic parameter, so no hot call goes through `dyn`. 133's took a pattern port, which the
operators sheet removes:

```rust
/// Build 133's scan implementation; replaced by `ScanUseCaseImpl<E: ScanEnv>`.
pub struct ScanUseCaseImpl {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/use_case.rs:35
/// Took a pattern port as a `dyn`; the operators sheet removes it and the collaborators are generic.
pub fn new(matcher: Arc<dyn PatternSemantics + Send + Sync>) -> Self {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/use_case.rs:61
```

The edge builds it once; lint calls `share` per call, `open` per worker, `scan` per file and `close` per worker. Every
generic store is `S: Tables`, whose `Writer` carries `TableFill`, because the fill hands the store's writer to the
language's `FactSource::fill(.., &mut dyn TableFill)` (one `dyn` call per column); each column is taken from the store's
spare (`TableFill::take`) and adopted by `column`, so nothing in execute holds a column between the language and the
store. Privately, the crate implements three ports for the open file over one per-file fill-on-first-use value
`FileInputs`: `ryo_operators::PlanInputs` (the file's lazy facts, the lent tree, carried and hosted rows),
`ryo_operators::Resources` (the worker's `Dictionary`, the file's bytes, batch rendering) and `ryo_screen::ScreenFile`
(decision 4). `PlanInputs<S>` answers `S::Table` handles; `fill` takes `&mut FileBuffers<S>` and writes through the
buffers' `prepare`/`write`; the scratch reads, packs, writes answers and releases through `FileBuffers::{read, pack,
write_answers, population, release}` (`FileBuffers::store` is private to operators; decision 8). The screen's `&self`
port is served from the same cache, once per relation, never per cell, as build 139 fills through a `RefCell` around the
language's supplier (`lazy.supplier.borrow_mut().fill_columns(..)`, `packet.rs:251`); its `words`, `rows_known` and
`any_word` answer screen's `PositionWords`, `RowsKnown` and `WordScan`; `text` answers a word's text from the worker's
dictionary and `any_word` hands `ScreenWord::Text` for a cell whose word has no run id (ledger L47); `parse` answers
`ParseRecovery::Recovered` when the lent file's `completeness.syntax` is `Incomplete` and `Whole` otherwise, and for a
file no language lends (build 139's `recovery`, check_session.rs:1098-1105, and its witness screen skipped on a recovered
parse, :1280). One `ScreenScratch` per worker and `Screens` (per language, and one for the unclaimed files), opened
beside that `Screens` and never shared by two languages (build 139's `pattern_cache`, made per reader visit,
check_session.rs:913; R-SCR-3). The words: at a
language's first file `scan` builds that language's `ryo_table::ReservedWords` once per worker (build 139's per-visit
`reader::public_words`, `check_session.rs:888-889`, ledger L63: `ReservedWords::new(absent word)`, `reserve` per
reserved word); `file_inputs/value.rs` builds one `ryo_table::WordMap` per file from packet.rs:104-120
(`WordMap::new(base renumbering, reserved)` then `own` per file word, through `Dictionary::base`,
`FrozenDictionary::same` and the run dictionary's `Intern::intern`; it keeps `base_word_sym` and the previous base,
build 139's `fact_word_base`; `run_word` where a cell is read); a fill opens `FileBuffers::write_filled` and ends with
`filled(Filler, &WordMap)`, the map as it stands after the fill; the store translates.

### 5g. What is not public, and the counts

| Side | Public items in the concept | In the draft |
|---|---|---|
| main f4ae3bd802 | 29 (execution 5, execution_runtime 22, core 2) + 75 re-exports | all go; `run_file` -> `scan`, `begin` -> `open` |
| build 133 f0219b3b3 | `ScanUseCase`, `scan`, `FoundRows` (2 methods), `FoundTarget`, `FoundCells`, `ScanCounters`, `ScanScratch`, `ScanError`, `WorkNotice`, `EnginePort::{state_for, measuring_state_for, ledger, scan}` | 4 names carried (`ScanUseCase`, `ScanScratch`, `ScanCounters`, `ScanError`), all changed |
| build 139 2a207464c | about 205 in 19 files | none public; listed in api.txt `# NO LONGER PUBLIC` |
| drafted | 132 public lines | — |

`DigestPort` (ledger row 79), `ObserverPort` (row 85) and core's `RunDecisions` (row 126) have their fates in api.txt
`# NO LONGER PUBLIC`; dropping the observer's per-step counts is decision 7. `StepCount` is plan's (one definition,
width
`u64`, which lint sums across files); this crate's per-file refusal is `FileRefusal` (programs' load-time refusal is
`RuleRefusal`); `Bytes` is the language's.

### 5u. Domain pattern

- `S: Tables` (its `Writer` carries `TableFill`), `Tables::{prepare, pack, read}`, `R: Run`: the domain contracts'
  names.
- **nu-hex 0.4.0** (tm-entries.md 5b): `src/domain/scanning/` is a concept. Its interface `Scanning` (crate-internal)
  is what `ScanUseCaseImpl::scan` asks per file: `reads` (what the enabled rules read, and `Screens::asked_first`),
  `answer` (one surviving rule's emitted root through `R: Run` over the scratch's `FileBuffers`, inputs filled on first
  use), `publish` (an `Answered` verdict's located nodes into rows, build 139's `publish_locations`). `ScanningService`
  is stateless; the use case calls it statically. Values: `scanning/{scan_scratch,file_answers,file_inputs}/value.rs`.
  Callers: the one use case; crossed once per file (a rule's `answer` once per emitted root); fixture: the real service
  over a fake `Run`; no `Option`, no bare primitive.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-execute`, `nu-hex-execute`, `idiomatic-rust`;
tm-entries.md):
rows V1, V15, V31, V56, V57, V77 FIXED; V42 is settled by decision 9.

- **One use case, one method** (`use-case-methods`, V31): `ScanUseCase::scan`; `share` and `open` are calls of its
  handle `ScanWorkers`, `close` and `symbols` calls of the scratch, still once per call and once per worker.
- **Full paths** (`import-directions`, V15): `ryo_execute::inbound::use_cases::scan::interface::ScanUseCase`,
  `ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl`; the root re-exports types only.
- **`ProjectTables`, `CrossFileSink`, `HostTables`** (V56, V57): project and lint, crates above, implement them, so none
  can be a port of this crate (a port's adapter lives in its own crate); they are value traits in the scan use case's
  `types.rs`.
- **No bare bool or tuple** (V1): `EnabledRule { syntax: SyntaxGate, rows: RowKeeping, .. }`, `ScanFile.naming:
  ryo_language::LanguageNaming` (the language's word for build 139's `explicit` flag), `FileAnswers.rules:
  Vec<RuleOutcome<S>>`.
- **Behaviour values** (V77): `ScanScratch` (`close`, `symbols`, `open_counters`) and `FileAnswers` (`clear`).
- **Generic ports against `use-case-ports`** (V42, decision 9): the screen and the run are called per file and are
  generic
  over the store, so an `Arc<dyn ..Port>` would need a `dyn` per cell read; the table spike computes about +0.7% on
  dagster for that (the table spike), and perf row 39 (native reads as columns, django 16.29 -> 13.93 CPU-s)
  rests on static per-cell reads.

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors (no use case).
- `src/inbound/use_cases.rs`: `pub mod scan;`; `src/inbound/use_cases/scan.rs`.
- `src/inbound/use_cases/scan/interface.rs`: `ScanUseCase`. `scan/use_case.rs`: `ScanUseCaseImpl` (and its `new`).
  `scan/use_case_test.rs`.
- `src/inbound/use_cases/scan/types.rs`: `ProjectTables`, `CrossFileSink`, `HostTables` (value traits), `ScanInputs`,
  `ScanLanguage`, `EnabledRule`, `EnabledRules`, `FileLanguage`, `ProjectNotes`, `ManifestRole`, `RequestPlace`,
  `ScanFile`, `SyntaxGate`, `RowKeeping`, `CarriedBlock`, `CarriedInput`, `CutFrontier`, `FileLend`, `ScanCounters`,
  `RuleCount`, `OpenCounters`. `scan/errors.rs`: `ScanError`.
  `scan/fixtures/fake.rs`: a recording `CrossFileSink`, fixed `ProjectTables` and a recording `HostTables` for the
  tests; `scan/fixtures/contract.rs`: the `ProjectTables`, `CrossFileSink` and `HostTables` cases.
- `src/domain/scanning.rs` (mod lines), `scanning/interface.rs`: `Scanning` (nu-hex 0.4.0, concept 0.2.0, PATTERN.md);
  `scanning/service.rs` (+ `service_test.rs`): `ScanningService` and `impl Scanning for ScanningService`, plus the
  impls of `ryo_operators::PlanInputs`, `ryo_operators::Resources` and `ryo_screen::ScreenFile` for the per-file
  fill-on-first-use value `FileInputs` (crate-private); `scanning/types.rs`: `RuleAnswer`, `RuleOutcome`,
  `PartialRead`, `PartialRelation`, `PartialCause`, `ProviderFault`, `BindingRefusal`, `ExecutePoint`; values
  `scanning/scan_scratch.rs` +
  `scan_scratch/value.rs` + `scan_scratch/value_test.rs` (`ScanScratch`), the same for `file_answers` (`FileAnswers`)
  and `file_inputs` (`FileInputs`); `scanning/errors.rs`: `FileRefusal`.
- Five crate-private concepts, each `src/domain/<concept>.rs` (mod lines) + `<concept>/interface.rs` (one
  `pub(crate)` trait named for the directory) + `<concept>/service.rs` (its `<Dir>Service`, the build 139 code moved
  as it is) + `service_test.rs`, so no moved file is over the file-length rule: `screening_pass/` (`ScreeningPass`:
  check_session.rs 1095-1178 and 1184-1320, the screen passes and the fill between them inside the lend, M15;
  `scan/use_case.rs` keeps the demand before the lend, 1009-1094, and 1321-1645); `carrying/` (`Carrying`: session.rs
  573-626, frontier.rs 10-185, certificate.rs); `crossing_origins/`
  (`CrossingOrigins`: demand.rs 408-540, contribution.rs 1-414); `completeness/` (`Completeness`: completeness.rs,
  coverage/service.rs 1-66 (`partial_of`; `unknown_message` moves to lint), trust/service.rs, session.rs 302-397, and
  the value `src/domain/completeness/relation_read.rs`
  - `src/domain/completeness/relation_read/value.rs` + `src/domain/completeness/relation_read/value_test.rs`);
  `file_relations/` (`FileRelations`: named.rs 61-119, refusal.rs 102-140, finish/host.rs, session.rs 398-472).
  `scanning/service.rs` keeps the publishing (session.rs 285-301, 473-572; answer.rs 59-100, 199-231, 261-267) and
  calls the five. The value `file_inputs` splits in two: `scanning/file_inputs/value.rs` (packet.rs 1-156, 158-225,
  the fill on first use) and `scanning/file_columns.rs` + `scanning/file_columns/value.rs` (packet.rs 241-595,
  reader.rs, host_columns.rs).
- The words: one `ReservedWords` per worker and language, built at the language's first file (ledger L63); the
  driver's kind and field words (`PlanInputs::kind_words`, `field_words`) are the language's kinds interned at that
  file (`check_session.rs:891`) and its field names (`:1134-1139`, per file when the language has no fixed fields;
  ledger L23); one `WordMap` per file (`WordMap::new(base renumbering,
  reserved)`, `own`, `run_word`), handed to `filled(Filler, &WordMap)` when a fill ends; the store translates, execute
  makes the map. `scanning/answer_words.rs` + `answer_words/value.rs`: `AnswerWords` and its read (answer.rs 1-58,
  268-340: `Words`, `Layout`, `typed`).

### 5j. Injection

Owner: dependency injection "makes testing so much easier"; the store must be swappable without contract changes.
PATTERN.md rule 3: long-lived collaborators go in at `new` as generic parameters; one environment trait once a service
holds another crate's service or more than three (form B); `dyn` only at a boundary crossed once per call or file;
per-worker state (the worker's store, its dictionary) is made from an injected factory into the worker's scratch; a
method takes only what it acts on; only edges name concrete types.

- **Form B.** The use case holds screen's preparer, the screening pass, the operators' run, programs' binder, tree's
  locate and the store factory, so its collaborators are one environment `E: ScanEnv`
  (`src/inbound/use_cases/scan/use_case.rs`,
  beside the struct). The edge names one marker type that implements it; a test names its own (`type Stores =
  RecordingStores`), as the DI prototype's `TestEnv` (di-prototype/).
- **The factory opens the worker.** `ScanWorkers::open` makes the worker's host buffers (`FileBuffers::open(&stores, share)`)
  and its dictionary into the scratch on the worker's thread, and `scan` opens each language's own `FileBuffers` the
  same way at its first file (decision 22); `close(self)` hands nothing back.
- **No method takes or returns a store** (checks/check-di.py): `scan` is not generic over the store (it is
  `Self::Store`), and every `S` left is a value's own parameter (`FileAnswers<S>`, `RuleAnswer<S>`), fixed by the
  factory
  the edge injects. The one lend out is `ScanScratch::symbols` (the dictionary, not the store).

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) cover this crate.

- The per-file inputs implement `PlanInputs<S>` with handles: the probe's execute body lends the screen a reader of the
  worker's store, then hands `run` the buffers mutably with no reader alive; it type-checks.
- Per-operator and per-stage CPU, runs and rows come from the kit's points in this crate and operators
  (`execute.rule.evaluate`, PATTERN.md section 9), the rest out of process by crate; build 139's step ledger was dormant
  (`configure` called nowhere since d93a15aab4; every `enter` returned at profile.rs:84) and is not carried.
- This crate CALLS `ryo_relations::Terms` (per cell, through relations' stateless `TermsService`, named where called;
  decision 28) and `ryo_tree::Locate` (through
  `ScanEnv::Locate`).

### 5r. No method hands out the store

No method of a use case or port takes or returns the worker's store (REVIEW-CHECKLIST.md C2); per-worker state is made
from the injected factory into the worker's scratch. What callers make in the worker's store reaches it this way, build
139's mechanism kept:

| caller | what it makes | how | build 139 |
|---|---|---|---|
| lint, once per job | the request's host tables, text interned beside them (decision 13) | `open` makes them from `ScanInputs.hosted: &[&dyn HostTables]` (one per request, `RequestPlace` indexes it): per host relation one writer of the worker's store prepared from `HostTables::shapes()`, filled by `HostTables::fill(n, &mut dictionary, &mut writer)`, finished and kept in the scratch until `close`; `PlanInputs::hosted` reads them by `EnabledRule.request` | `visit` takes the caller's `host: impl FnMut(usize, &mut Run) -> Result<Tables>` (check_session.rs:880) and calls it in its set-up once per needed binding (`:957`), which runs `bind_tables` (check_session/hosted.rs:56-134) in the worker's run |
| lint, per file | reads the answers | nothing to make: answers are `S::Answers` (M1), read without the store; their words through the `AnswerWords` beside them | `Reported.rows` with its `Layout.words` |
| project, per file | the file's project tables | `file_tables(&self, file, notes, language, wanted, &mut Dictionary, &mut [&mut dyn TableFill])`: `scan` prepares one store writer per wanted relation, lends `fills[n]` for `wanted[n]` with the worker's dictionary, and finishes each into the file's table | `Layout::read_file` then `Layout::slice(&self, run, ..)`, writing into the worker's run (project.rs:159-260) |
| project, per file | the carried blocks and each cut rule's part | `scan` packs each distinct carried table (`FileBuffers::pack`) and hands `rows(file, CarriedBlock, S::Packed)`, then `frontier(file, rule, request, CutFrontier)` per cut rule | `World::carry` packs inside `visit` (mechanisms.md M3); `world.frontiers[slot]` |

- **The fill form.** A port this crate calls is lent the worker's dictionary and a store writer as `&mut dyn TableFill`,
  as the language's `FactSource::fill(.., &mut Dictionary, &mut dyn TableFill)` is: columns come from the store's spare
  (`TableFill::take`) and go back by `column`, so no cell is copied outside the store (PATTERN.md section 8), and the
  `dyn` is the fill sink's, crossed per column. The lend is PATTERN.md section 7's "lent within one call, never kept"
  (decision 14).
- **Crossings.** `HostTables` once per worker per request (its `fill` once per host relation), `ProjectTables` once per
  file. No per-cell crossing.
- **Who implements.** lint `HostTables` (build 139's `bind_tables` cell conversion: Text through the dictionary, File by
  the path's place in the run, a row naming a file not in the run left out; widths and kinds checked at its admission,
  so
  `fill` cannot fail); project `ProjectTables` (fills) and `CrossFileSink` (packed blocks and each cut rule's part).
- **A hosted File cell's number is the same in every worker**: it is numbered by its path's place in `run.paths`
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:628` to :633), and every worker's run shares
  that one list (`local.run.paths = Arc::clone(paths)`,
  `@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:148`,
  and :84), the session's sources in order (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:896`).
- **Tests.** `open_makes_each_request_host_tables_once`; `host_tables_contract` beside the `ProjectTables` and
  `CrossFileSink` cases; `share_binds_nothing` counts `intern` and `bind` calls across `share` (zero);
  `a_language_is_bound_once_per_worker_on_its_first_file` counts them across `open` (zero) and `scan`.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 149 boundary-contract tests through `run_file` | main `execution/tests/boundary_contract/**` (162 files) | **restated**, by group, against `scan`: 96 here (section 11); main's two observer tests (decision 7) and `public_open_refuses_file_outside_request` (no file outside the request reaches `scan`: lint enables a file's rules) are not restated. They build main's `PreparedExecutionProgram`, `FileRunInput` and `FactsWorker`, which go; what they assert (rule order, intents, delivery, partiality, refusal order, shared walk, union rows) is behaviour this crate keeps |
| 54 execution use-case tests, 1 scenario | main `execution/src/inbound/use_cases/execution/**` | read one by one. 3 here (the empty request, `capability`, `dispatch`); 48 prove an operator's meaning and go to domain/operators; `edge_columns`, `errored_rule` to inbound/lint; `project_input` to project |
| 13 file-analysis tests | main `core/src/application/file_analysis/service_test*` | split: `visit`, `capture`, `failure`, `recovery`, `resident` restated against `scan`; `gating` to screen, `replay` to cache, `manifest` to project |
| 4 file-pass case tests (19 labelled cases) | main `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}` | **restated**: `demand` (a relation no running rule reads is not asked for) and `lifetimes` (rows released after their last reader) are the two properties this crate must keep |
| 22 scan scenarios, 3 tests | 133 `engine/src/inbound/use_cases/scan/{acceptance.feature, use_case_test*}` | **restated** where the behaviour exists (the two keyed-fill scenarios are not: fills are whole): "a relation no enabled program reads is never filled", "a file without a rule's anchor costs that rule no step", "a node whose input is empty in the file is never evaluated", "a table is made on its first read and once, however many programs read it", "a refused or partial relation is a fault, never empty rows" are this crate's contract tests; the operator-meaning ones (as-of, group-max, follow) belong to operators; the three work-allowance scenarios are not carried (no code on main or build 139) |
| 5 provider-fault tests | build 139 `X/check_session/refusal_test.rs` | carried as they are (they test `ProviderFault`, which moves unchanged) |
| 4 fill tests | build 139 `X/reader_run/packet.rs` (`resolving_published_terms_...`, `reset_reclaims_a_local_population_...`, `a_relation_the_provider_does_not_advertise_...`, `a_diagnostic_identity_is_local_...`) | carried, private to the crate |
| 3 answer tests | build 139 `X/finish/answer.rs` 1, `X/finish/session.rs` 2 | carried; `closed_span_after_an_unlocated_node_places_the_finding` is the one test of locating rows while the tree is lent |
| twelve workloads, identical findings | evidence repository `build/ports/short-check.sh` | the gate; not a seam test |
| the seams | none on either side | **new**: `scan_crosses_the_language_once_per_file` (row 24); `a_relation_is_filled_up_front_or_on_first_read_once` (row 12, decision 25); `a_language_binds_only_the_job_s_rules`, `a_file_demand_is_made_once_per_selection`, `each_language_runs_over_its_own_file_buffers` (decisions 22 to 24); `a_walk_failure_or_no_delivery_is_a_scan_error`, `a_refused_project_table_is_a_scan_error`, `an_unread_file_carries_the_read_s_cause`, `a_certified_rule_is_published_not_evaluated` (section 7's scenarios); `a_language_is_bound_once_per_worker_on_its_first_file` (decision 2); `file_answers_are_the_only_output` (no write to project state); `share_binds_nothing`; `a_rule_that_needs_accepted_syntax_answers_syntax_rejected`, `an_unbound_rule_is_refused_in_every_file_of_its_language`, `notes_and_manifest_go_up_only_when_wanted`, `equal_crossings_of_two_cut_rules_share_one_block`, `the_screening_pass_is_handed_the_lend` (decisions 15 to 18) |

### 6n. Hot data stays in the store: zero allocations per cell, crossings equal to the cells read

Owner: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". PATTERN.md section 8 gives the five layers; these tests are layer 4 for `scan`.

**The fixture** (`tests/allocations.rs`, `tests/crossings.rs` and `tests/screen_file.rs`: three test binaries, one
`#[test]` each, so no other test's allocations are counted), built as PATTERN.md section 7's testing line says:
`ScanUseCaseImpl::<TestEnv>::new(..)`, where `TestEnv` names:

- the table fixtures' `CountingStore` as `Stores` (a `StoreFactory`);
- the real `ryo_operators::RunService`, so the kernels run for real;
- a screen fake that answers `Run` for every pair.
A fixture language fills one relation of N rows through `&mut dyn TableFill`, by `take`, `push` and `column`. One
prepared
program holds two rules:
- (1) a `select` whose predicate reads two columns of that relation in place, its output gathered by the store;
- (2) an antijoin of that relation with a computed table on a key column (the table spike C's keyed read, where
  `column_into` copied 2,007,200 cells on dagster on build 139); the keys are read through the store's `Copy` cursor and
  the test counts no copied cell.
The scheduler fixture runs one worker on the test's thread. `dhat::Alloc` is the binary's `#[global_allocator]`, its
counts read from `dhat::HeapStats::get()` (build 139's counter; ledger L2).

| Test | What it asserts | Why |
|---|---|---|
| `scan_allocates_nothing_per_cell` | one warm-up `scan` of a file at N = 100,000; then the allocations of `scan` for a file at N = 1,000 equal those for a file at N = 100,000 (`dhat::HeapStats::get().total_blocks` around each `scan`). The findings equal a plain expected table | allocations independent of N: no cell of the file is copied into anything `scan` owns |
| `scan_crossings_equal_the_cells_read` | on the same two files, per file: `owned_cell == 0`; `fact_cell + fact_at == 3 * N` (the select's two predicate columns plus the key column, each cell read once; the gathered output is the store's `gathered_cells`, not a read); `cell == fact_cell`; and `read`, `write`, `prepare`, `distinct`, `column` (the cursors) and `fact_read` are equal at N = 1,000 and N = 100,000 | the table spike C's counters (domain/table/spec.md section 8 H10: `owned_cell` 0, `fact_cell` = `cell`): every per-cell crossing is an in-place read of a filled table, and set calls never scale with rows |
| `screen_file_lends_filled_relations` | execute's per-file view as `ScreenFile`: `facts(a)` then `facts(b)` (which fills `b`) leaves `a`'s reader readable. A second `facts(a)` fills nothing. Neither call allocates per cell | earlier readers survive a later fill (the table contract's A5; screen sheet 5n) |

Never in a release build: `CountingStore` and `Crossings` exist only under `ryo_table`'s `fixtures` feature, and `dhat`
only as a `[dev-dependencies]` entry (tm-entries.md 6c).

Their tests.tsv rows:

| source_rev | source_path | test_name | destination_path | kind |
|---|---|---|---|---|
| - | - | `scan_allocates_nothing_per_cell` | crates/application/idiomatic-sh-ryo-execute/tests/allocations.rs | new |
| - | - | `scan_crossings_equal_the_cells_read` | crates/application/idiomatic-sh-ryo-execute/tests/crossings.rs | new |
| - | - | `screen_file_lends_filled_relations` | crates/application/idiomatic-sh-ryo-execute/tests/screen_file.rs | new |

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names execute, then the three the brief marks at risk, then rows whose code
sits in `visit` though another crate owns them.

| Row | Gain (measured) | State | What in the draft keeps it |
|---|---|---|---|
| 6 | three drivers joined (LOSS: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms) | live | No admission in this crate: `open` takes `Programs` already admitted and `scan` takes `EnabledRules`; nothing here re-shapes a request. The double admission (SDK `admit`, `entry.rs:477`, then `Batch::admit`, `batch.rs:384`) is lint's and programs' to make one (mechanisms.md M48) |
| 9 | keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | live | No keep flag and no cache in any signature; a file's tree, words and bytes are borrowed for one `scan` and gone at its end; the memory budget reaches the store's constructor, not this crate |
| 12 | fill on first use (not measured) | live | The crate's private `PlanInputs::fill` fills a relation whole the first time a step or the screen reads it, once per file (`NumberedFacts::fill_columns`, `named.rs:77`; `fills_are_complete`, `:91`); up front, between the screens, only what build 139 fills up front: every demanded relation when the language's fills are not complete, else the screen's `asked_first`, the relations the language never answers and the node tables (`check_session.rs:1209-1219`; decision 25). The fill writes through `FileBuffers::write_filled` with the file's `WordMap` into the worker's store (decision 8) |
| 15 | several files through one operator start (slower, +0.894 CPU-s) | lost | Nothing to keep: `scan` is one file; the interface does not batch files |
| 18 | typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | live | `RuleAnswer::Rows { rows: S::Answers }`, the store's packed answer rows, each typed row written once through `write_answers(&prepared, rows)`, each typed row written once (table decision 13, store decision 9), as build 139's typed rows (M1); handed up once in `FileAnswers`, no per-row callback (133's `FoundRows::found`). The place is two columns of the located table, built by `gather` and per-column writes with prepared shapes made once per worker (spike F8, D2) |
| 20 | one shared plan per reader, step results reused per file version (64.06 -> 52.95 CPU-s) | live | the worker's reader plan is merged once per language, on its first file of it, as build 139's visit set-up (`merged.add`, `:981`; M8), over the job's rules (decision 23); `scan` runs every enabled rule of a file over its language's one `FileBuffers` (decision 22), so a step shared by two rules is made once per file |
| 38 | empty-run propagation (Django 16.28 -> 14.34) | live | Inside `Run::run` ("stops at the first empty gate"); this crate calls `run` per emitted root, never per step; a stop leaf fills its relation through this crate's `PlanInputs::fill`, the relation's one whole fill of the file, and finds no row (operators decision 11; build 139's `fill_len`, `fill_len.rs:24-30`) |
| 41 | known-empty before the step; per-node data flat at plan load (26.49 -> 18.14) | live | The flat per-node data is `PreparedProgram`'s (operators), built once; the known-empty test is in `run`; `scan` adds no per-step crossing |
| 47 | old engine stages 1-9 (228.6 -> 32.6) | lost | Its two ideas live on as rows 7 and 19, both kept (below and the screen sheet) |
| 8 | pack lowered once per request (888 -> 586 M instructions) | live, at risk | `scan` takes rule ordinals into one prepared set, never a plan per rule; nothing in `open` or `scan` lowers |
| 13 | one frozen prepared set for every worker (ten cores fastapi 3.62 -> 1.38 CPU-s; prep 1.637 against 0.351 s) | parked: 89d13a19e | not this crate's item (gate-outcome.md gives it to programs, symbols, screen, operators, lint, scheduler); a language is bound once per worker, on its first file (decision 2); the frozen set is a later iteration through `ScanWorkers::share` (levers.md L7). One scratch per worker, one dictionary and one set of prepared shapes per worker; one `BoundPrograms` and one `FileBuffers` per worker and language (decision 22) |
| 7 | file-local rules leave the cross-file phase; inputs released after the last reader (dagster 26.13 -> 22.12; 1,245 -> 477 MiB) | live | `CrossFileSink::rows` is sent only what the plan's cut says crosses; file-local rules answer in `RuleAnswer` and send nothing. Equal crossings of several rules share one `CarriedBlock`, carried once per file, as build 139's shared `Rc<Block>` |
| 22 | columns and indexes once per file version (-5.6 s) | live | `scan` is called once per file version (aliases are lint's mapping); one frame per file serves every rule (`frame.get_or_insert_with`, `:1556`) |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | live | `scan` lends the file once (`reader.visit`, `:1621`); screen, fill and every rule read through that one lend |
| 37 | pools for columns and tables (-14 to -17%) | live | every store of the worker is made from the injected `StoreFactory::worker(share)` on its thread (the host buffers in `open`, each language's buffers at its first file) and `close` ends them on that worker, all drawing on the thread's one column pool; a table is made and released on one worker; no call hands the store in or out |
| 49 | requirement cache per prepared program and reader | live | lives in screen's prepared `Screens`; `scan` only reads it |
| 50, 51 | file versions shared by inode and content; absence known from the read | live | `ScanFile.read` is the corpus's `FileVersion` or `CorpusError`; `versions` and its `std::fs::read` leave this crate |
| 54 | `PoolBudget::for_workers` | live | the store's constructor (store sheet); `dispatch`'s call at `worker.rs:194` leaves |
| 39 | native reads as columns (django 16.29 -> 13.93 CPU-s) | live | every read in `scan` is static: `ScanEnv::Run: Run<Store>` and the store type fixed by the injected factory (`ScanWorkers::Store`), so a kernel reads cells through `Tables::Reader` and `ColumnRead::at` inlined, never `dyn`; a lent Symbol column is translated through the file's `WordMap` by the store, as build 139's word cache (mechanisms.md M13) |

**Where each gain's change lands.** Inside this crate alone: row 9 (`887a8531e7`: nothing of the keep switch or parse
cache is in a signature), row 22 (one frame per file version), row 24 (one lend per file, inside `scan`), row 12's
per-file cache (`4b6cf1c93b`: private behind `PlanInputs` and `ScreenFile`, decision 4), the reverted two-step fill
(`1cfebbdfe3`, `d0b8ea76b6`: the order of fill and screen is inside `scan`), and row 7's per-file half (what a file
carries, from the cut). Across crates: row 12 as a whole (operators' `PlanInputs::fill`, screen's `ScreenFile::facts`,
the language's `FactSource::fill`), row 13 (programs, symbols, operators, screen, store, scheduler), row 18
(`a28abaab18`: the packed answer is the store's `AnswerRows`; this crate writes each kept row once through
`Tables::write_answers`),
row 20 (`5aee5787c1`: plan and programs build the shared plan), row 37 (the store's pools; the factory is injected at
`new` and `open` makes the store, so a pool change is the store's alone), row 6 (admission: lint and programs), rows 50
and 51 (corpus, plus execute's content grouping for row 50).

## 8. Benchmarks that cover it

| Benchmark | Where | Reaches for on build 139 | After the draft |
|---|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` (and `tm`) | build 139 `X/../benches/lint_image` (own workspace) | the SDK only (`ryo::languages::Language`, `Linter`) | unchanged: they call the SDK; nothing in this listing is named by them. They are the measure of "not lost" for every row in section 7 |
| the twelve workloads and the bar table | evidence `build/ports/short-check.sh`, `build/tm-int/scripts/window-nine.sh` | the built binaries | unchanged |
| the node-counter readers | build 139 `crates/ryo/crates/benchmark/src/application/profile_evidence.rs:325`, `.../outbound/engine/adapters/local/writer.rs:24` | the tracing event `ryo::node_counters` with fields `runs`, `nodes`, emitted by the SDK from `Clock` (`entry.rs:404-405`) | lint's report adapter emits the same event from the sum of `ScanCounters::{step_runs, nodes_made}`, which `scan` reads from `FileBuffers::counts`; target and field names do not change |
| the facts bench | main `execution_runtime/benches/performance/facts/bench.rs` | `FactsPort` memory and spill adapters | gone on build 139; its subject is the store's |
| `benchmark/benches/performance/execution` | both sides | the benchmark crate's own process-execution port | not this crate (same word, different thing) |
| the crate bench | `benches/performance.rs` | — | `scan_workers/share`, `scan_workers/open`, `scan_use_case/scan`, `screening_pass/pass` at N and 4N through the public `new` with `InstrumentsOff`; with the instruction counts by crate (`price-root-split.py`) the per-crate measures the gate has |

Where build 139 takes the two counts the event carries, once per visit after its files, in a product build:

```rust
/// Counts a visit's operator step runs; `ScanCounters::step_runs` carries it to lint's event.
clocks.node_runs += exec.stats.total_runs;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1651
/// Counts the distinct nodes a visit made, after its files; `ScanCounters::nodes_made` carries each file's new ones.
clocks.nodes_made += exec.made.iter().filter(|made| **made).count() as u64;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1652
```

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, measure
`measure` is imported because the crate's services take the injected kit `I:
ryo_measure::instruments::interface::Instruments` (PATTERN.md section 9).
CROSSED: per file

- Directions: `application` may import `domain` and `outbound`, and `screen` before `execute`: table, symbols,
  relations,
  operators, plan, programs and tree are domain; screen is the lower application crate; language and corpus are
  outbound. From `plan` it names the cut's `Crossing` (`StepCount` is operators'). It imports no `ryoql`, no `project`
  (project imports this crate:
  `CrossFileSink`, `PartialRead`, `RuleAnswer`, `ProjectTables`), no `scheduler` or `cache` (lint's), no `store` (tables
  stay generic, `S: Tables`). It imports `tree` for one concrete type used privately: the language's
  `NumberedReader::visit(.., &mut ryo_tree::FileTree, ..)` writes the file's tree into a tree the caller hands in, and
  the scratch keeps one and reuses it for every file; and for `Locate` (`ScanEnv::Locate`).
- Same-layer imports: this crate imports `screen` and is imported by `project`, application -> application edges allowed
  when acyclic (decision 6; `check-graph.py`'s MAY).
- No layout word in a signature: answers are `S::Answers`; no `Vec<u64>`, `Box<[u64]>`, `cols`, `Rc<Table>`; no slot,
  no `World`, no `Run`, no `Batch`.
- Crossing frequency: `share` once per call; `open` and `close` once per worker; `scan` once per file version; the
  screening pass once per file; `Run::run` once per emitted root per file; the language's lend once per file; the ports
  once per file (`ProjectTables`) or per worker per request (`HostTables`). Nothing per row or per cell crosses this
  crate's boundary. The store type is fixed at compile time; the screen and the run are generic. The `dyn` left: the
  language's numbered reader, `&dyn ProjectTables`, `&dyn HostTables` and `&dyn FileProject` (once per call or file),
  and
  `&mut dyn TableFill` (once per filled column, the fill sink's). Inside `scan`, per cell, only build 139's work
  remains:
  building an answer reads the emit's rows through column cursors and gathers (no reader or shape made per cell or per
  file:
  spike F8, D2), and a lent Symbol column is translated once through the file's `WordMap` by the store (mechanisms.md
  M13; measured at the gate, row 39).
- nu-hex inside: `src/inbound/use_cases/scan` (the traits and impl), `src/domain` (scanning and the five concepts). The
  crate takes the workspace's lints, not build 139's executor table.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; the outcome)

1. **How a file comes in: `scan` lends it.** Example: build 139's language owns the per-file loop
   (`NumberedReader::visit` calls back once per file, `named.rs:161`) and the tree it lends dies with the callback
   (`check_session.rs:1095`). Why: if `scan` took a lent file, lint would call the language and compute each file's
   demand
   itself, and locating rows, named tables and project-layout tables would happen in lint's callback, outside this
   crate. Outcome: `scan(ScanFile)` with the file's identity and bytes; this crate asks the language once per file (row
   24) through the language's numbered lend and keeps "one file" whole. Accepted (owner: accept all picks for now).
2. **When a worker binds.** Example: each shard of `dispatch` reads one reader's files (replay/batch.rs:599-606) and
   its visit binds only the bindings those files select, for that reader (`needed`, `check_session.rs:898-906`,
   `:952-953`), and merges a shared plan (`:952-990`), interning into its own `Run`. Why: binding every language at
   `open` would bind languages a worker never reads, a cost build 139 does not pay. Outcome: a worker binds a language
   (or the unclaimed set) once, on its first file of it inside `scan`, over the job's rules (decision 23):
   `Bind::bind`, the reader plan merged, the screens prepared, the language's `FileBuffers` opened (mechanisms.md M8,
   M14; decision 22); each node's bound record is made at its first ask (operators, owner D1); programs owns the
   binding code (`Bind::bind -> BoundPrograms`); `open` binds nothing. The frozen set every worker reads (perf row 13,
   a parked prototype, never measured on build 139) is a later perf iteration through `share`. Made, classed the
   code's way (owner D1: "1. im not folowing").
3. **Where cross-file data crosses a file.** Example: `visit` writes into `World` itself (`contribute`, `:1563`;
   `insert_empty`, `:1526`; `world.unavailable`, `:1502-1506`) and calls `Layout::slice` (`:1426`). Why: project is
   above
   execute, so execute cannot name project's types, and a file must neither write the cross-file state nor reach into
   it; the population (`collect`, `project.rs:52-120`) must be built by one crate. Outcome: going up, this crate's
   `CrossFileSink<S>` (`rows`, `frontier`, `notes`, `manifest`) is implemented by project's per-worker hand-over; coming
   down, project builds the population once per request and lends each file its slice through `ProjectTables`, declared
   here. Accepted (owner: accept all picks for now).
4. **One per-file fill behind two fact ports.** Example: build 139's content screen fills facts through a closure
   (`contents.excludes(.., |out| ..)`, `:1175`) and the steps through the executor's `Provider` (`packet.rs:471`),
   sharing one `Lazy` per file (`packet.rs:35`). Why: fill on first use (row 12) holds only if both read through the
   same
   per-file cache. Outcome: screen's `ScreenFile` (it asks things a kernel never does: `rows_known` without filling, the
   certified projections) and operators' `PlanInputs` stay two ports, with one private per-file value implementing
   `PlanInputs`, `Resources` and `ScreenFile` behind them, and a seam test that a relation is filled at most once per
   file
   whichever side reads first. Accepted (owner: accept all picks for now).
5. **What form answers take.** Example: build 139 hands up `Reported { rows: Vec<answer::Row> }` with `Row { layout:
   Arc<Layout>, words: Box<[u64]>, place }` and a shared `Arc<RwLock<Words>>` dictionary (`answer.rs:18, 101`).
   Outcome: packed answer rows as build 139, owned by store: one `Row { layout, words, place }` per kept row, the layout
   shared per emit and the words in the answer dictionary behind its lock (`answer.rs:16-30`, `:100-105`, `:293-340`;
   `report.rs:5-9`), held in the store's `AnswerRows` (`Tables::Answers`, each typed row written once through
   `Tables::write_answers`, as `typed` builds `Row.words`); `RuleAnswer::Rows { rows: S::Answers }` (mechanisms.md M1).
   Row 18
   (retained answer rows 329 -> 58 MB) is these rows. Measured at the gate: row 18 on dagster, peak memory and retained
   answer bytes no worse than build 139 (58,324,039 bytes). Answers as store tables is a later perf iteration. Made
   (owner: make it now).

6. **Same-layer imports.** Example: `ScanEnv::PrepareScreens` and `ScreeningPassService<Sc: ScreenUseCase, I>` name
   application/screen, and project's `CrossFileSink` and `ProjectTables` impls name this crate; the plan's direction
   table let application import domain and outbound only, while `checks/check-graph.py` allows
   application -> application. Why: the screen runs inside the file's lend (decision 1), and the cross-file hand-over
   must have one type on both sides (decision 3). Outcome: same-layer imports are allowed when there is no loop (screen
   < execute < project), written into
   the plan's import rules. Accepted (owner: accept all picks for now).
7. **Main's observer port: not carried.** Example: `ObserverPort { fed, totals, handed, handovers }`
   (`execution_runtime/src/outbound/observer/interface.rs:25` on main, ledger row 85), set by core's lint use case
   (`use_case.rs:170`, `counting`) and read by counting tests; build 139 has no reader of per-step fed rows or per-file
   handover counts (its counters are `Clock`, read through `entry.rs:404-405`). Why: a designed contract is not removed
   on dead-code evidence without asking. Outcome: per-file counts come back by value in `ScanCounters`; the per-step fed
   rows go, and main's two observer tests are not restated. `DigestPort` (row 79) is `ryo_cache::KeyWriter`. Accepted
   (owner: accept all picks for now).
8. **Who holds the worker's store while a file runs.** Example: operators' `run(.., &mut FileBuffers<S>, &mut
   impl PlanInputs, ..)` holds the buffers, which own the store, while the language fills into `&mut dyn
   TableFill`, a writer of that same store, and this crate also writes answer, carried, host and project tables.
   Why: one store per worker (rows 37, 54). Outcome: one memory pool per worker, owned by operators'
   `FileBuffers` (a worker's stores, one per buffers, all draw on its thread's one column pool; decision 22) and lent
   back and forth: `run` passes the buffers to the inputs when a relation is asked for
   (`PlanInputs::fill(.., &mut FileBuffers<S>)`), and this crate reaches the store only through the buffers'
   `prepare`, `write`, `read`, `write_answers`, `pack`, `population`, `release`. Accepted (owner: accept all picks for
   now).
9. **Generic ports against `use-case-ports`.** The scan use case holds its collaborators as type parameters, against
   Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Outcome: generic ports, per
   PATTERN.md rule 3, one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it. A `dyn` per cell read
   costs about +0.7% on dagster by the table spike (the table spike), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests
   on
   static reads; `use-case-ports`' generic form admits it. Settled.
10. **Build 133's `WorkNotice` and work allowance.** Example: build 133 told a rule when its work
   in a file passed a budget; neither main nor build 139 has the code. Why: the memory budget (`MemoryPort`) and the
   per-file counts (decision 7) cover the need. Outcome: not brought back; a later feature, measured on its own when it
   comes. Accepted (owner: sure.).
11. **Three build 133 contracts with no fate.** Example: `FileScanUseCase` (the per-file scan),
   `TextIds` (the SDK's text ids for a provider) and `PlanCodecPort` (a plan's bytes) exist only at f0219b3b3. Outcome:
   `FileScanUseCase` is this crate's `ScanUseCase`, `TextIds` is domain/symbols' intern (`TextId`), `PlanCodecPort` is
   dropped (plans are prepared once per load in memory; the cache keeps findings only, outbound/cache 14.4); each fate
   is stated here. Accepted (owner: sure.).
12. **Build 133 scenarios of the restored files.** Example: 16 of build 133's scan scenarios and 8
   of its load scenarios (application/execute moves.tsv:26, domain/programs moves.tsv:14, :43). Why: a behaviour that
   still exists keeps its proof. Outcome: restated: as-of (3), group-max, group-ordinal and follow as domain/operators'
   operator tests; written rows made once, the field test, the empty-by-keys join, a key asked twice and the own tree's
   embedded elements as this crate's scan scenarios; the rule set, the keyless join, 65 columns and a fixed name stated
   twice as domain/programs' load scenarios (15 rows); the keyed fills (2: fills are whole, build 139's
   `packet.rs:210`, `:251`), the allowance (3), statistics (2), pack-of-another-engine and cached-pack scenarios stay
   at f0219b3b3. Accepted (owner: sure.).
13. **Host text cells (dataflow.md D15).** Example: build 139's `bind_tables` interns host text into the worker's run
   (`run.sym`, check_session/hosted.rs:111-114). Outcome: the worker's dictionary is lent mutably beside a store writer,
   by `open` to lint's `HostTables::fill(n, &mut Dictionary, &mut dyn TableFill)`, which numbers each host Text cell as
   build 139 does (section 5r). Accepted (owner: sure.).
14. **The fill form for ports this crate calls.** Example: lint's host rows and project's per-file tables reach the
    worker's store through `HostTables::fill(n, &mut Dictionary, &mut dyn TableFill)` and
    `ProjectTables::file_tables(.., &mut Dictionary, &mut [&mut dyn TableFill])` (section 5r), the form the
    language's `FactSource::fill(.., &mut Dictionary, &mut dyn TableFill)` has. Why: the alternative, cells handed as
    text for this crate to intern, would carry an owned list of cells (against PATTERN.md section 8) and move lint's
    and project's cell conversions here. Outcome: execute lends `HostTables::fill` and `ProjectTables::file_tables`
    the worker's dictionary and the store writers for one call, as build 139 writes into the worker's run; PATTERN.md
    section 7: lent within one call, never kept. Accepted (owner: "sure whatever those look fine").

15. **The hand-over key between execute and project.** Example: build 139 keeps one frontier per answer slot
    (`world.frontiers.insert(slot, frontier)`, `frontier.rs:182`), a list of (cut input, `Rc<Block>`) parts whose
    blocks equal crossings share (`produced`, `carried_bases`); its output numbers are used only inside one visit
    (`:91`, `:151`). Why: a `CrossingOutput` is one worker's and one language's number (decision 27), which project
    cannot map to a rule input. Outcome: `rows(file, CarriedBlock, S::Packed)` per distinct block of the file, then
    `frontier(file, rule, request, CutFrontier)` per enabled cut rule, naming one `CarriedInput` per crossing of its cut
    in plan's `Cut.crossing` order; project names the same key. Made.
16. **How a binding refusal reaches lint.** Example: build 139 answers each slot of a refused binding with its
    `Refusal` (`check_session.rs:1041`, `:1054-1056`). Why: programs' `RuleRefusal` is not `Clone`, and lint turns a
    refusal into its sentence. Outcome: `FileRefusal::Unbound(BindingRefusal)`, the refusal's `Display` rendered once
    per worker and language at the bind. Made.
17. **How the screening pass reaches the lend.** Example: build 139's screens and fill run inside the `visit`
    callback (`check_session.rs:1095`, `:1175`, `:1223`, `:1286`). Why: the scratch outlives the lend. Outcome:
    `ScreeningPass::pass(file, FileLend, scratch)`, called inside the lend. Made.
18. **Who says a file's project notes are wanted.** Example: build 139 asks the notes and sends the contribution from
    the file's project slots and the manifest names (`check_session.rs:1075-1092`, `:1115-1124`). Why: those slots are
    lint's. Outcome: `ScanFile.project: ProjectNotes { Wanted { manifest: ManifestRole }, Unwanted }`, decided by lint
    per file; `notes` carries the writing language. Made.
19. **How workers share the one injected `Locate`.** Example: `Locate::place_of(&mut self, ..)` keeps one file's line
    starts. Why: one instance held by a `Send + Sync` use case cannot be called from every worker. Outcome:
    `ScanEnv::Locate: Locate + Clone + Send + Sync`, cloned into each scratch at `open`; `LocateService` derives
    `Clone`. Made.

20. **Who types answer rows and holds their words.** Example: build 139's `typed` (answer.rs:293-340) reads the run's
    paths and texts and numbers them into `Layout.words`, an `Arc<RwLock<Words>>` per run (answer.rs:16-58). Why: those
    reads are this crate's; the store packs cells only (store decision 9). Outcome: `typed`, `Layout` and the words move
    here; each `RuleAnswer::Rows` carries the worker's `AnswerWords`; lint decodes through `AnswerWords::read`. Made.
21. **How a named relation's partial read is carried.** Example: build 139 keeps a named relation's partial reason by
    schema name and adds it as it is to the rule's unknowns (`check_session.rs:1514-1523`). Why: `PartialRead.relation`
    was a catalog `Relation` only. Outcome: `PartialRelation { Catalog(Relation), Named(RelationName) }`. Made.
22. **How many file buffers a worker keeps.** Example: build 139 makes a fresh `Exec::new(&plan)` per reader visit
    (`check_session.rs:990`) over thread-local pools (`finish.rs:155-185`). Why: operators keeps a node's first-ask
    records in the buffers keyed by node, so two languages' plans in one set would read each other's records (ledger
    L22). Outcome: one `FileBuffers` per language the worker scans (and one for the unclaimed set), opened from the
    injected factory beside that language's `BoundPrograms` at its first file; `open`'s host buffers hold the request's
    host tables; every store of the worker draws on its thread's one column pool. Made, a reading of the code.
23. **Which rules a worker binds.** Example: build 139's `needed` marks the bindings the shard's files select
    (`check_session.rs:898-906`) and binds only those (`:952-953`), counting each in `requirement_bindings` (`:958`).
    Outcome: `open(&shared, share, JobRules)`, the job's rules computed by lint from the files it gave the job; a
    language binds over those only (ledger L46). `open` relies on a job's files being one language's, as lint
    dispatches them (build 139's per-reader dispatch, replay/batch.rs:599-606). Made, a reading of the code.
24. **How often a file's demand is made.** Example: build 139 makes a `FileDemand` once per distinct selection and
    keeps it in `demands` keyed by `jobs.common_id()` (`check_session.rs:917-931`, `:1048-1053`). Outcome:
    `EnabledRules { selection: SelectionNumber, rules }`, numbered by lint; the scratch keeps the demand per selection
    (ledger L46). Made, a reading of the code.
25. **Which relations are filled before the checks screen.** Example: `lazy_fills = fills_are_complete()` and the
    `missing` set (`check_session.rs:1209-1219`); the partial reads that fill records (`:1231-1243`) keep a rule from
    certification (`:1301`). Outcome: every demanded relation when `FactSource::fills_are_complete` answers
    `Incomplete`; otherwise the screen's `asked_first`, those `WalkEngine::coverage` answers `Absent` and the node
    tables; every other relation on its first read. Made, a reading of the code.
26. **How a project read's failure reaches lint.** Example: build 139 answers every rule of the file with the
    project's text (`project.rs:219`, `:233`; `check_session.rs:1416-1420`). Outcome: `FileRefusal::Project(ProjectRefusal)`
    inside `ScanError::ProjectTables`. Made, structure.
27. **Who numbers a crossing's output.** Example: `Registry::identify` keys an output on the projection made with the
    worker's driver (`contribution.rs:47-85`, `:88-`). Outcome: a private `CrossingOutput` (`pub(crate)`), numbered per
    worker and language where this crate binds the projections (ledger L75, L62); no port names it. Made, structure.
28. **How the crate reaches `Terms`.** Outcome: relations' stateless `TermsService`, named and built where called,
    as relations' spec.md section 9 allows (ledger L60); not through `ScanEnv`. Made, structure.
29. **Points for `share`'s freeze and declared terms.** Example: `Shared<'p> = ScanInputs<'p>`: `share` calls no
    dictionary and no `Terms`; programs interns the declared terms at load, inside its `programs.load` points.
    Outcome: `execute.share` only; no point that measures no call. Made, structure.
30. **How an answer table is typed and published.** Example: build 139's scan (`finish/session.rs:434`) and its
    cross-file `evaluate_covered` (`:264`) both call `publish_table` (`:523-544`), which types each kept row through the
    run's lazily filled `Words` (answer.rs:51-54, :275-329). Outcome: one public `AnswerTable { table, prepared }.publish(answer_words,
    buffers, AnswerEmit { subject, key, rows, admitted, origin }, words, paths, place)` and `AnswerWords::new` per
    run; the scan's evaluated rules and project's cross-file answers both call it, once per answer, never per row; a
    word enters only when a kept row names it. The checks screen's certified rows keep build 139's separate
    `publish_locations` (crate-private `Scanning::publish`). Made, a reading of the code (PM ruling on R-EX-8).

## 11. Not checked

- **The binding.** Build 139's binding (rule x host tables) is one ordinal only if one load has one set of host
  declarations, which the programs sheet assumes and does not prove. How lint maps an ordinal back to (request, rule,
  slot) is not checked.
- **The 149 boundary-contract tests:** every one of main's 149 boundary-contract tests (61 files under
  `@f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/`, `#[test]` counted per file) has one tests.tsv row:
  96 here (main's two observer tests and `public_open_refuses_file_outside_request` are not restated), 38
  application/project, 10 domain/plan, 2 domain/programs; the 11 of
  `project_phase/{cutting,rewrites,lineage}` were added (plan 10, project 1). checks/tests-coverage.py enumerates only
  build 139's and the restored files, so these were matched by a per-file count. The 54 use-case tests were read one by
  one and placed by what they prove. Build 133's 22 scan scenarios: 11 restated here, the operator-meaning ones in
  domain/operators, the rest at f0219b3b3 (tests-coverage.tsv "not restored"; decision 12).
- **The middle of `visit`** (`:1130-1374`: provider facts and words, the content screen with `populate`, the lazy fills,
  partial coverage, named tables, operator columns) was read in outline. The work orders give every line of the range
  one owner (checks/coverage.py): `check_session.rs` 1009-1178 and 1184-1645 go to this crate's `scan/use_case.rs`, only
  1179-1183 (the `Demand` handed to `populate`) to the screen's `types.rs`; inside the range the screen is reached by
  calls only (`contents.excludes` at `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175`, `screen.exclude`
  at :1286), with the fill between them at :1223 (`packet.fill_numbered`), the order mechanisms.md M15 keeps.
- **A job's files are one language's.** `open` binds over the job's whole `JobRules`, which equals build 139's per-reader
  `needed` because lint dispatches one language's files per job, as build 139 (replay/batch.rs:599-606).
- **Line and column location** needs the bytes and an offset only (`coordinates.rs:16`), so it is domain/tree's
  `ryo_tree::Locate` (concept `locate/`), the one home execute and project both call (project decision 8).
- **The executor's `Clock` timings** (`prepare`, `read_parse`, `screen`, `evaluate`, ...) are not on the contract: only
  `node_runs` and `nodes_made` are read outside the executor (`entry.rs:404-405` and the two benchmark files); no reader
  of the executor's `Clock` exists outside `crates/executor` at 2a207464c (`git grep -w Clock`: the command line's
  `cli/src/timings.rs:178` and the harness's `benchmark/src/application/measurement/phases.rs:11` are their own structs
  of that name). No engine crate reads a clock: the clock keys come only from the injected run-counters adapter
  (`InstrumentsRunCountersAdapter`), zero under `InstrumentsOff`; build 139's `bench-hooks` feature no longer exists.
- **Tastemaker:** build 139's stale `crates/ryo/tastemaker.toml` line 71 is reported, not fixed.
- **Lines naming a ryo_table type** depend on the table contract (the table spike).

## Other crates

- `ScanEnv` holds `PrepareScreens` (M14) and `Locate`; no `LocateService` is named in this crate.
- `open`, per worker and job: the job's `JobRules`, `Dictionary::seeded(programs.symbols())` (M12) and the host tables;
  on the worker's first file of a language (or of the unclaimed set), `Bind::bind` over the job's rules, its
  `BoundPrograms` and its own `FileBuffers` kept in the scratch, then `prepare_screens`.
- Host tables: lint's private `RequestHosts` implements `HostTables`; lint decodes answers through
  `ScanScratch::symbols`.
- The screen's `fixtures` feature is a dev-dependency here, to run screen's ScreenFile contract cases. Build 139's `versions`
  grouping is lint's, with its test `one_path_seen_under_two_corpus_values_with_one_disk_identity_is_read_once`. M33's
  helper is `SpreadUseCase::spread` (scheduler). `ReaderPlan`'s code is programs' (`bind/service.rs`)
  and plan's (`logical`).
- Named relations: `indent-region` and `mention` are named relations of the languages that declare them, read through
  the named path (`FactSource::named`) like any declared relation, with no catalog `Relation` (owner D2, ledger L4).
- The column index (`ryo_table::ColumnIndex`, ledger L34) is read by the line probe, which moves with finish.rs:1069-1117
  to domain/operators (ledger L23); this crate holds no index of its own.
- answer.rs 1-58 and 268-340 (`Words`, `Layout`, `typed`) are this crate's (store decision 9); 101-105 is the
  store's `AnswerRows`, 107-198 and 232-260 lint's decoding; the per-file word translation's owner is the store; every
  test-group destination follows the
  one rule `<x>_test/<group>/test.rs` (127 rows).

## Profiling

Takes the kit: `ScanUseCaseImpl::new` (`E::Instruments`), `ScreeningPassService::new`. Points: one `ExecutePoint` enum
on the listing (private) with `From<ExecutePoint> for PointName`:

- `execute.open` (`Open`): build 139's `Clock.prepare`, the host tables (:957)
- `execute.open.host_tables` (`OpenHostTables`)
- `execute.open.seeded` (`OpenSeeded`)
- `execute.open.tree` (`OpenTree`)
- `execute.share` (`Share`)
- `execute.scan` (`Scan`)
- `execute.scan.bind` (`ScanBind`): build 139's `Clock.prepare` per visit (:897-914, :950-991)
- `execute.scan.demand` (`ScanDemand`): `Clock.prepare` per file (:1019-1064)
- `execute.scan.read_parse` (`ScanReadParse`): `Clock.read_parse` (:1069-1147)
- `execute.scan.contents` (`ScanContents`): `Clock.screen`, first part (:1148-1201)
- `execute.scan.fill` (`ScanFill`): `Clock.read_parse` (:1202-1278)
- `execute.scan.checks` (`ScanChecks`): `Clock.screen`, second part, and `Clock.bound_proofs` (:1279-1314)
- `execute.scan.publish` (`ScanPublish`): inside `.checks`, `Clock.bound_proofs` (:1302-1307)
- `execute.scan.named` (`ScanNamed`): `Clock.read_parse` (:1335-1359)
- `execute.scan.project_tables` (`ScanProjectTables`): `Clock.evaluate` (:1392-1431)
- `execute.scan.clear` (`ScanClear`): no clock (:1617)
- `execute.scan.next_file` (`ScanNextFile`): `Clock.evaluate` (:1432)
- `execute.rule.frame` (`RuleFrame`): `Clock.evaluate` (:1374-1611), as every `execute.rule.*`
- `execute.rule.coverage` (`RuleCoverage`)
- `execute.rule.evaluate` (`RuleEvaluate`)
- `execute.rule.carry` (`RuleCarry`)
- `execute.carry.gather` (`CarryGather`): inside `.rule.carry`, `Clock.evaluate`
- `execute.rule.reachable_partials` (`RuleReachablePartials`)
- `execute.rule.covered_empty` (`RuleCoveredEmpty`)
- `execute.rule.locate` (`RuleLocate`)
- `execute.close` (`Close`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- locate one row: none: per-row
- decode a filled node cell (`file_node`): none: per-cell
- line count of the file (host relation): none: per-element

Swappable parts injected through `new`: the screening pass: contents screen, fill, checks screen, publish of `Answered`
(M15).

Landing-gate lines (per-step points):

- `execute.scan` and its eleven `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.
- The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.
- `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster, with
  InstrumentsOff.
- The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build 139
  on fastapi and dagster, with InstrumentsOff.

Clock keys: build 139's printed clock keys this crate keeps (see the work order's OWNS) are filled only by the injected
run-counters adapter at this crate's points; no engine code reads a clock and this crate names no clock crate
(`no-local-timing`). Default and gate builds compose `InstrumentsOff`, so the keys print 0 there; real readings come
from
ryo-profile and the metered images (`*_metered` with `RYO_INSTRUMENTS=run_counters`), where the per-phase comparison
with
build 139 runs (profiling.md 1.7).

Kit and private services: the five crate-private unit services (`ScanningService`, `CarryingService`,
`CrossingOriginsService`, `CompletenessService`, `FileRelationsService`) take no kit (PATTERN.md section 9 rule 1);
`ScanUseCaseImpl` enters every point but the screening pass's around its calls into them, and `ScreeningPassService`
enters `execute.scan.contents`, `.fill`, `.checks`, `.publish`. The last four points (`.open.seeded`, `.open.tree`,
`.scan.clear`, `.scan.next_file`) are the once-per-worker and per-file calls of symbols and tree their specs assign to
the caller. The `ScreeningPass` and `ScreenedFile` lines sit
under PORTS.
