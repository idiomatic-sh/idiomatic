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
/// Main's constructor taking nothing; `ScanUseCaseImpl::new` takes its ten collaborators instead.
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
/// Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target.
let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
/// Build 139 binds clause words into the run dictionary; the screen's preparation does it in the worker's dictionary.
let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
/// Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target.
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
/// Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target.
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
/// Build 139 makes the executor over that plan per reader visit; the operators' run over the prepared group's `FileBuffers` takes its place.
let mut exec = Exec::new(&plan);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990
/// Build 139's binding of one program to a reader and its host tables; domain/programs' `Bind::bind` now.
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
/// One bound program on build 139 (19 public fields); `BoundPrograms` now.
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
/// All bindings of a shard; `BoundPrograms` per worker now.
pub struct Bindings<'p> { index: Vec<usize>, entries: Vec<Result<Bound<'p>>> }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:550
/// The shared reader plan of a shard; plan's and programs' now.
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
/// Finish the merged plan on the owner before spread.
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
/// Opens the reference reader on first use; worker open selects the registered typed reader for the job.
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
/// Makes a file version's columns once; one unrestricted frame per file version (row 22).
let version = version.get_or_init(|| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1544
/// Builds the step frame every rule of the file shares.
let make_frame = || finish::session::frame(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1547
/// Sends a cut rule's crossing rows to the cross-file world; `CrossFileSink::carry` now, packed by cross_file in the worker.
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
/// Writes a certified answer's rows; the publication of a verified ExactCandidate, kept here.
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

The listing has 204 public lines (124 USE CASES, 54 PORTS, 26 FACTORIES) plus the private lines under NO
LONGER PUBLIC,
against 29 public items on main (plus 75 re-exports) and about 205 on build 139. It uses the names of domain/programs
(`Programs`, `BoundPrograms`, `Bind`, `RuleRefusal`, `LinkedLanguage`), domain/operators (`RuleOrdinal`, `Run`,
`StepCount`, `HostedNumber`, `OperatorFault`), application/screen (`ScreenUseCase`, `PrepareScreensUseCase`,
`ScreenFile`, `ScreenLanguage`) and application/project, which implements this crate's `CrossFileSink` and
`ProjectTables`.

### 5a. The claim it starts from, checked

The public file result carries both counters and status. Source evidence for the numbered lend follows.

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

- Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target.
- **The cross-file hand-over is declared here**: `application` is ordered `screen < execute < project`, so this crate
  declares `CrossFileSink<S>` and project implements it.
- **133's `WorkNotice`** has no code on main or build 139, so it is not drafted (decision 10).

### 5b. The calls: `share`, `open`, `scan`, `close`

**Call preparation.** Lint supplies ScanLoad pairs, canonical bindings and ScanInputs.targets.
A BindingPlace resolves to the load,
rule, slice, actual HostSource pairs and BindingLayout. Assign a distinct BaseAlias to each distinct supplied table
or layout part in that load. Map the place to its per-load BindingNumber and pass WorkerRule records to Bind.
For each ScanTarget, partition only its BindingPlaces by load. Include a target for unclaimed files.
Seed each group from Programs::symbols(),
use Programs::absent_word(), reserve unknown reasons in canonical order and intern ordinary kind spellings by actual
kind code. Lend the same kind_words to Bind and Prepare.
Bind, then call prepare_screens(programs, requirements, bound, admitted, target, symbols) for admitted roots.
Freeze after both operations. Borrow BoundPrograms and Screens from FrozenScan for the call.

A homogeneous job keeps its qualified places. Open clones the injected locator by value,
seeds from the frozen dictionary and takes its WorkerShare from active shards. One thread-local pool serves host
buffers and separate evaluator buffers per active plan, including unclaimed. Share completed matcher-free recipes
across workers. Keep each worker's 4096-slot tagged
text memo and first-ask records across files. Clone prepared literal patterns on first use. Keep constants worker-local.
Charge shared preparation counts once across shards, including requirement-cache insertion only on a miss.

### 5c. What `share` and `scan` take

Fill only host sources referenced by this job. Copy distinct_pairs and literal_positions once per file.
HostTables::fill validates actual cells and width,
retaining a refusal for dependent bindings only. Select supplied tables by alias. Memoize demand for Common and
discard Individual demand with the file. Record initial refusals before testing for work. If no runnable binding or
project contribution remains, return without a lend. For a notes-only file, still deliver requested notes and manifest.
Union reads_in_visit() over active layouts with contribution intent before requesting notes.
Checks uses witness only on precollected rows; Known includes typed empty. Discard Unavailable output.
Filter by bound.reads(binding) before emit or crossings. Union Render and screen needs by binding.
Keep one visit across loads. Populate each live BindingLayout once, with the actual path, observer and notes.
A successful in-visit layout read counts one regardless of relation count, a slice counts zero. On a layout fault
fail the entire file. Return accumulated ScanResult.counters on either status. Lint merges them before handling status.

FileVersion contains bytes and stamp. Its executable permission supplies host facts.

### 5d. What `scan` hands up

Match buffers.table(node) after run. Materialized supplies an owned cheap handle, so publish or pack
can borrow the same buffers mutably. Prepare each emit layout on first ordinary or certified publication. Every admits
all rows. Only Listed skips null
File/Node subjects, tests other File/Node subjects against admitted files, and admits primitive subjects even for an
empty list. Convert the source absent identity to NULL before ordinary symbol interning. Type candidates in source
order, interning texts and paths before deduplication. EveryRow
retains duplicates; OnePerKey retains the lexicographically first typed payload. Write each retained row once with
writer.answer(values.into_boxed_slice(), place). Return the same run's AnswerWords with Rows for decoding.
Answer preserves conversion diagnostics. Fill preserves relation and width/length errors. Provider preserves the
producing language, actual named or catalog spelling and ProviderFault. Ordinary supplier errors remain Relation.

**Frontiers.** Register only projections without demands or tree filters. Reuse a registered output only for empty
local coverage; share base tables independently. Call the sink once with the source, buffers, file and an iterator of zero or more CarryTable items.
Cross_file binds one private source mapper and one WorkerTransfer for that call. It publishes each successful block
before polling again; a refusal preserves previous blocks and leaves the remaining iterator unpolled. Send one
frontier per binding and request, preserving Rows, Empty with partials, Refused and SyntaxRejected. Finalize the
transfer world once at shard end.

### 5e. The ports and the failures

Read Programs::coverage(rule, slice) from admission. Preserve positive rows and the first
partial of a fill. For incomplete inputs, evaluate and publish inside FileBuffers::with_restricted_frame.
It restores the shared results in the same store. Unrestricted bindings reuse them. Propagate
repository/file uncertainty from input nodes before publication. Withhold uncertain negative/group results; exclude
affected right partitions before as-of ranking. A fault calls ended then request_ended, retaining bound records.
Host current-file, executable and read-failure facts come from ScanFile.read and independent ScanFile.executable. Filesystem.file
is partial for a missing file, complete for a present unreadable file; filesystem.read-failure stays complete.
Bypass contents exclusion on failed reads and cut bindings. ExactCandidate needs scratch proof; a failed candidate
runs. DeferredEmpty commits only after coverage.
Certify only eligible projected rows with no cut, layout
or partials, after late unknowns. Read surviving unique named schemas once in name order.
Refuse each requested schema with "provider returned the wrong number of named tables" on length mismatch.
Otherwise retain each result, error and partial separately.

### 5f. How it is built

AnswerTable<S>::publish<L> types rows through the configured backend; FileBuffers<S> owns its store.
ScanUseCaseImpl::new(pass, run, stores, bind, prepare, locate, catalog, terms, openers, instruments).

FileInputs implements PlanInputs and ScreenFile. FileResources owns the only mutable run dictionary.
Pass both views to run. The driver lends resources.symbols() to fill. They share the numbered supplier by scoped
interior borrow, held only during synchronous fill or render. Open write_filled(&prepared), lend the filler and
file dictionary to the provider, then keep buffers.filled(filler)? in the slot. For an answered whole bind,
walk catalog.columns(relation) in order. Check Node, Span and File extents against raw(slot) at their position.
On the first nonempty Symbol, bind_words initializes the slot map once. Preserve interning before later faults.
On success use bound(slot). A partial, empty or nonsymbol fill builds no map. Cache base Half translations by identity,
clear the own prefix per file and extend by exclusive u64 offsets with checked TextId reads. Keep each slot snapshot.
A malformed lazy fill overwrites affected job slots late; eager refusal retains its provider and relation.
Keep file and named dictionaries separate. Clear file indexes at the boundary and retain worker-bound records.

The SDK keeps checked metadata and its typed opener at the same ordinal; CLI registers pairs in provider order.
Pass Openers to new between Terms and Instruments. Open each active claimed ordinal once at worker open.
Keep the boxed WholeFileWorker in job scratch. Unclaimed files use the no-lend path.
Scan lends a WorkerFile to the selected worker once per file. Its visit_with enters the retained TypedReader.
Borrow the active state separately from the worker entry; restore the entry on every returned status.
Inside WorkerFile, erase only the source-level carry call. The concrete sink binds the source mapper and consumes the
borrowed crossing stream in order. Cell reads and render stay generic.
TypedReader visits a NumberedConsumer; consume<F: FactSource> retains F through the lend, pass and renderer.
Pull one request, render through F, intern by spelling, emit immediately, and stop before the tail on error.

**Native and rendered values.** Prefer an actual reader table for Nodes, Edges, Places and TokenLinks.
Use the injected Catalog for effective extent and tree reading.
Check token order before native access. Render and FitsRendered demand a native tree even with no native base. Size
tree writers by vocabulary width. Expose Fixed field
words only for fixed vocabularies, otherwise rebuild File words per visit. Union screens.tree_needs(binding) with
bound.reads(binding)?.tree by BindingNumber.
Supply ScreenFile::find, field_words and projection_domain from this binding's actual state. Only a successfully
prepared, demanded projection needs its domain. A step-scoped renderer borrows disjoint provider, file words and run
words; translate Rendered by spelling. NotApplicable adds no row. Unsupported returns its context and reason. Keep the
owned CapturePath stable while capture interns; check path membership and symbol range, preserving present empty text.

### 5g. What is not public, and the counts

| Side | Public items in the concept | In the draft |
|---|---|---|
| main f4ae3bd802 | 29 (execution 5, execution_runtime 22, core 2) + 75 re-exports | all go; `run_file` -> `scan`, `begin` -> `open` |
| build 133 f0219b3b3 | `ScanUseCase`, `scan`, `FoundRows` (2 methods), `FoundTarget`, `FoundCells`, `ScanCounters`, `ScanScratch`, `ScanError`, `WorkNotice`, `EnginePort::{state_for, measuring_state_for, ledger, scan}` | 4 names carried (`ScanUseCase`, `ScanScratch`, `ScanCounters`, `ScanError`), all changed |
| build 139 2a207464c | about 205 in 19 files | none public; listed in api.txt `# NO LONGER PUBLIC` |
| drafted | 204 public lines | — |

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
  use), `publish` (a verified ExactCandidate verdict's located nodes into rows, build 139's `publish_locations`). `ScanningService`
  is stateless; the use case calls it statically. Values: `scanning/{scan_scratch,file_answers,file_inputs}/value.rs`.
  Callers: the one use case; crossed once per file (a rule's `answer` once per emitted root); fixture: the real service
  over a fake `Run`; no `Option`, no bare primitive.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-execute`, `nu-hex-execute`, `idiomatic-rust`;
tm-entries.md):
rows V1, V15, V31, V56, V57, V77 FIXED; V42 is settled by decision 9.

- **One use case, one method** (`use-case-methods`, V31): `ScanUseCase::scan`; `share` and `open` are calls of its
  handle `ScanWorkers`. The caller closes each job scratch after its final file.
- **Full paths** (`import-directions`, V15): `ryo_execute::inbound::use_cases::scan::interface::ScanUseCase`,
  `ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl`; the root re-exports types only.
- **`ProjectTables`, `CrossFileSink`, `HostTables`** (V56, V57): project and lint, crates above, implement them, so none
  can be a port of this crate (a port's adapter lives in its own crate); they are value traits in the scan use case's
  `types.rs`.
- **No bare bool or tuple** (V1): `EnabledRule { syntax: SyntaxGate, rows: RowKeeping, .. }`, `ScanFile.naming:
  ryo_language::LanguageNaming` (the language's word for build 139's `explicit` flag), `FileAnswers.rules:
  Vec<RuleOutcome<S>>`.
- **Behaviour values** (V77): `ScanScratch` (`close`, `open_counters`) and `FileAnswers` (`clear`).
- **Generic ports against `use-case-ports`** (V42, decision 9): the screen and the run are called per file and are
  generic
  over the store, so an `Arc<dyn ..Port>` would need a `dyn` per cell read; the table spike computes about +0.7% on
  dagster for that (the table spike), and perf row 39 (native reads as columns, django 16.29 -> 13.93 CPU-s)
  rests on static per-cell reads.

Price L19 fill caching and L21 in-place reads independently. Execute owns the fill between screen's contents and checks.
L20 and L44 have joint costs. Verify L7 in tests.tsv:164 and price buffer-set creation separately from scan.clear.

**Files.**

- `src/domain/scanning/file_inputs.rs` (mod lines only)

- `src/domain/scanning/file_answers.rs` (mod lines only), `src/domain/scanning/file_answers/value.rs` (file outcomes).

- `src/domain/scanning/answer_words.rs` (mod lines only), `src/domain/scanning/answer_words/value.rs` (answer words).

- `src/domain.rs` (mod lines only)

- `src/inbound.rs` (mod lines only)

- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors (no use case).
- `src/inbound/use_cases.rs`: `pub mod scan;`
- `src/inbound/use_cases/scan.rs` (mod lines only)
- `src/inbound/use_cases/scan/interface.rs`: `ScanUseCase`. `scan/use_case.rs`: `ScanUseCaseImpl` (and its `new`).
  `scan/use_case_test.rs`.
- `src/inbound/use_cases/scan/types.rs`: `ProjectTables`, `CrossFileSink`, `HostTables`, `WholeFileOpeners`,
`WholeFileWorker` (value traits),
  the scoped `WorkerFile` and `ScanInputs`,
  `ScanTarget`, `ScanLanguage`, `EnabledRule`, `EnabledRules`, `FileLanguage`, `ProjectNotes`, `ManifestRole`, `RequestPlace`,
  `ScanFile`, `SyntaxGate`, `RowKeeping`, `CarriedBlock`, `CarriedInput`, `CutFrontier`, `FileLend`, `ScanCounters`,
  `RuleCount`, `OpenCounters`. `scan/errors.rs`: `ScanError`.
  `tests/support/mocks.rs`: a recording `CrossFileSink`, fixed `ProjectTables` and a recording `HostTables` for the
  private scan tests.
- `src/domain/scanning.rs` (mod lines), `scanning/interface.rs`: `Scanning` (nu-hex 0.4.0, concept 0.2.0, PATTERN.md);
  `scanning/service.rs` (+ `service_test.rs`): `ScanningService` and `impl Scanning for ScanningService`, plus the
  impls of `ryo_operators::PlanInputs`, `ryo_operators::Resources` and `ryo_screen::ScreenFile` for the per-file
  fill-on-first-use value `FileInputs` (crate-private); `scanning/types.rs`: `RuleAnswer`, `RuleOutcome`,
  `PartialRead`, `PartialRelation`, `PartialCause`, `ProviderFault`, `BindingRefusal`, `ExecutePoint`; values
  `src/domain/scanning/scan_scratch.rs` (mod lines only)
  
  `scan_scratch/value.rs` + `scan_scratch/value_test.rs` (`ScanScratch`), the same for `file_answers` (`FileAnswers`)
  and `file_inputs` (`FileInputs`); `scanning/errors.rs`: `FileRefusal`.
- Five concepts, each `src/domain/<concept>.rs` (mod lines) + `<concept>/interface.rs` (one
  public ScreeningPass port or a crate-private trait named for the directory) + `<concept>/service.rs` (its
  `<Dir>Service`, the build 139 code moved
  as it is) + `service_test.rs`, so no moved file is over the file-length rule: `screening_pass/` (`ScreeningPass`:
  check_session.rs 1095-1178 and 1184-1320, the screen passes and the fill between them inside the lend, M15;
  `scan/use_case.rs` keeps the demand before the lend, 1009-1094, and 1321-1645); `carrying/` (`Carrying`: session.rs
  573-626, frontier.rs 10-185, certificate.rs); `crossing_origins/`
  (`CrossingOrigins`: demand.rs 408-540, contribution.rs 1-414); `completeness/` (`Completeness`: completeness.rs,
  coverage/service.rs 1-66 (`partial_of`; `unknown_message` moves to lint), trust/service.rs, session.rs 302-397, and
  the value
  - `src/domain/completeness/relation_read.rs` (mod lines only)
  - `src/domain/completeness/relation_read/value.rs` + `src/domain/completeness/relation_read/value_test.rs`);
  `file_relations/` (`FileRelations`: named.rs 61-119, refusal.rs 102-140, finish/host.rs, session.rs 398-472).
  `scanning/service.rs` keeps the publishing (session.rs 285-301, 473-572; answer.rs 59-100, 199-231, 261-267) and
  calls the five. The value `file_inputs` splits in two: `scanning/file_inputs/value.rs` (packet.rs 1-156, 158-225,
  the fill on first use) and the column reader
  - `src/domain/scanning/file_columns.rs` (mod lines only)
  - `scanning/file_columns/value.rs` (packet.rs 241-595,
  reader.rs, host_columns.rs).
- Reserve unknown reasons and intern ordinary kinds in shared preparation. Read dynamic field names per file.
  Build lazy per-slot word snapshots after provider return. Clear the suffix at the boundary.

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
  and a separate dictionary and evaluator per active prepared graph on the worker thread (decision 22); `close(self)`
  hands nothing back.
- **No method takes or returns a store** (checks/check-di.py): `scan` is not generic over the store (it is
  `Self::Store`), and every `S` left is a value's own parameter (`FileAnswers<S>`, `RuleAnswer<S>`), fixed by the
  factory
  the edge injects. CarrySource lends the active graph dictionary during pack.

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) cover this crate.

- The per-file inputs implement `PlanInputs<S>` with handles: the probe's execute body lends the screen a reader of the
  worker's store, then hands `run` the buffers mutably with no reader alive; it type-checks.
- Per-operator and per-stage CPU, runs and rows come from the kit's points in this crate and operators
  (`execute.rule.evaluate`, PATTERN.md section 9), the rest out of process by crate; build 139's step ledger was dormant
  (`configure` called nowhere since d93a15aab4; every `enter` returned at profile.rs:84) and is not carried.
- The edge injects Locate, Catalog, Terms and Openers through new. The scratch retains its concrete locator clone.

### 5r. No method hands out the store

BindingPlace indexes the canonical load, ordinal, slice, actual host sources and layout. JobRules selects those places.
Fill each live selected layout once per file using its path, observer and notes. Reuse its tables only for matching
bindings.

Open write_filled(&prepared), lend filler and file dictionary, validate with filled(filler); bind_words on the
first eligible column, then bound.

Restate the ScreenFile cases in the private FileInputs test with local providers. Lint decodes through answer.words.read().

### Self-contained tests and public consumers

Execute's integration tests and benchmark use private test support. The local reader, store factory, point recorder,
binder, screen preparer and host writer use the ordinary imported interfaces. Construct Programs and BoundPrograms
locally from LoadEntry and BindEntry values. EmptyPrepare returns Screens::empty().
Exercise execute’s calls to project, sink and host mocks and test ScreeningPassService directly.

The following items lack a direct name in another listing, probe or composition path, or have only an inferred use.

| Items | Public consumer or private destination |
|---|---|
| Selection::Common, SelectionNumber | EnabledRules carries the caller's selection. |
| ManifestRole, ManifestRole::NotManifest | ProjectNotes::Wanted carries the role. |
| SyntaxGate::AcceptedOnly | EnabledRule carries the caller's syntax policy. |
| RuleCount, ScanCounters::files_lent | ScanResult carries rule counts and the file count lint reports as parses. |
| ScanError, ScanError::NotDelivered | ScanResult carries a failed visit. |
| FileLend, FileLend::NotLent | A ScreeningPass implementation receives every lend. |
| WitnessAvailability | A ProjectTables implementation returns the witness state. |
| ScanScratch::open_counters, OpenCounters | Lint aggregates each worker's requirement counters. |
| ProviderFault::{FileNotVisited, NodeOutsideTable, SpanOutsideFile} | Lint maps each fault to a distinct diagnostic. |
| ScanScratch::screen_with, ScreenedFile::rules | The concrete pass owns the two-pass body. The driver reads dispositions privately. |

The ordinary populated graph input for the two-root case is tracked in spec section 11.
The worker replacement in tests/worker.rs implements WorkerState over its own job selection and visit count.
Production binds the same associated Scratch type to ScanScratch.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 149 boundary-contract tests through `run_file` | main `execution/tests/boundary_contract/**` (162 files) | **restated**, by group, against `scan`: 96 here (section 11); main's two observer tests (decision 7) and `public_open_refuses_file_outside_request` (no file outside the request reaches `scan`: lint enables a file's rules) are not restated. They build main's `PreparedExecutionProgram`, `FileRunInput` and `FactsWorker`, which go; what they assert (rule order, intents, delivery, partiality, refusal order, shared walk, union rows) is behaviour this crate keeps |
| 54 execution use-case tests, 1 scenario | main `execution/src/inbound/use_cases/execution/**` | read one by one. 3 here (the empty request, `capability`, `dispatch`); 48 prove an operator's meaning and go to domain/operators; `edge_columns`, `errored_rule` to inbound/lint; `project_input` to project |
| 13 file-analysis tests | main `core/src/application/file_analysis/service_test*` | split: `visit`, `capture`, `failure`, `recovery`, `resident` restated against `scan`; `gating` to screen, `replay` to cache, `manifest` to project |
| 4 file-pass case tests (19 labelled cases) | main `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}` | **restated**: `demand` (a relation no running rule reads is not asked for) and `lifetimes` (rows released after their last reader) are the two properties this crate must keep |
| 22 scan scenarios, 3 tests | 133 `engine/src/inbound/use_cases/scan/{acceptance.feature, use_case_test*}` | **restated** where the behaviour exists (the two keyed-fill scenarios are not: fills are whole): "a relation no enabled program reads is never filled", "a file without a rule's anchor costs that rule no step", "a node whose input is empty in the file is never evaluated", "a table is made on its first read and once, however many programs read it", "positive rows survive with partials; withhold uncertain negatives and report a refused supplier separately" are this crate's contract tests; the operator-meaning ones (as-of, group-max, follow) belong to operators; the three work-allowance scenarios are not carried (no code on main or build 139) |
| 5 provider-fault tests | build 139 `X/check_session/refusal_test.rs` | carried as they are (they test `ProviderFault`, which moves unchanged) |
| 4 fill tests | build 139 `X/reader_run/packet.rs` (`resolving_published_terms_...`, `reset_reclaims_a_local_population_...`, `a_relation_the_provider_does_not_advertise_...`, `a_diagnostic_identity_is_local_...`) | carried, private to the crate |
| 3 answer tests | build 139 `X/finish/answer.rs` 1, `X/finish/session.rs` 2 | carried; `closed_span_after_an_unlocated_node_places_the_finding` is the one test of locating rows while the tree is lent |
| twelve workloads, identical findings | evidence repository `build/ports/short-check.sh` | the gate; not a seam test |
| the seams | none on either side | **new**: `scan_crosses_the_language_once_per_file` (row 24); `a_relation_is_filled_up_front_or_on_first_read_once` (row 12, decision 25); `qualified_job_selects_only_its_bindings`, `a_file_demand_is_made_once_per_selection`, `each_prepared_group_runs_over_its_own_file_buffers` (decisions 22 to 24); `a_walk_failure_or_no_delivery_is_a_scan_error`, `a_refused_project_table_is_a_scan_error`, `an_unread_file_carries_the_read_s_cause`, `a_certified_rule_is_published_not_evaluated` (section 7's scenarios); `owner_prepares_each_compatible_group_once` (decision 2); `file_answers_are_the_only_output` (no write to project state); `share_freezes_before_spread`; `a_rule_that_needs_accepted_syntax_answers_syntax_rejected`, `an_unbound_rule_is_refused_in_every_file_of_its_language`, `notes_and_manifest_go_up_only_when_wanted`, `equal_crossings_of_two_cut_rules_share_one_block`, `the_screening_pass_is_handed_the_lend` (decisions 15 to 18) |

### 6n. Hot data stays in the store: zero allocations per cell, crossings equal to the cells read

Owner: hot data is never copied outside the store "bc we're DIing the store around"; "how can we promise this will
actually be implemented like that". PATTERN.md section 8 gives the five layers; these tests are layer 4 for `scan`.

**The fixture** (`tests/allocations.rs`, `tests/crossings.rs` and `src/domain/scanning/file_inputs/value_test.rs`: two
test binaries and a module test, one
`#[test]` each, so no other test's allocations are counted), built as PATTERN.md section 7's testing line says:
`ScanUseCaseImpl::<TestEnv>::new(..)`, where `TestEnv` names:

- a local StoreFactory supplying a counting store with separate fact and owned reader/cursor counters and local no-op instrumentation;
- the local CrossingRun implementing Run: compare two lent columns at the select root and read the key cursor at the
  antijoin root;
- an ordinal opener registry over the concrete fixture reader;
- a screen fake that answers `Run` for every pair.
Use equal predicate columns and keys disjoint from the right side, so both roots retain every input row.
CrossingRun seeds each root with the original table handle. Count actual reader operations.
A fixture language fills one relation of N rows through `&mut dyn TableFill`, by `take`, `push` and `column`. One
prepared
program holds two rules:
- (1) a `select` whose predicate reads two columns of that relation in place, its output gathered by the store;
- (2) an antijoin of that relation with a computed table on a key column (the table spike C's keyed read, where
  `column_into` copied 2,007,200 cells on dagster on build 139); the keys are read through the store's `Copy` cursor and
  the test counts no copied cell.
The local test driver runs one worker on the test's thread. `dhat::Alloc` is the binary's `#[global_allocator]`, its
counts read from `dhat::HeapStats::get()` (build 139's counter; ledger L2).

| Test | What it asserts | Why |
|---|---|---|
| `scan_allocates_nothing_per_cell` | one warm-up `scan` of a file at N = 100,000; then the allocations of `scan` for a file at N = 1,000 equal those at N = 4,000 and 100,000 (`dhat::HeapStats::get().total_blocks` around each `scan`). The findings equal a plain expected table | allocations independent of N: no cell of the file is copied into anything `scan` owns |
| `scan_crossings_equal_the_cells_read` | on the same two files, per file: `owned_cell == 0`; `fact_cell + fact_at == 3 * N` (the select's two predicate columns plus the key column, each cell read once; the gathered output is the store's `gathered_cells`, not a read); `cell_reads == fact_cell`; and owned_at is zero and set_calls are equal at N = 1,000, 4,000 and 100,000 | the table spike C's counters (domain/table/spec.md section 8 H10: `owned_cell` 0, `fact_cell` = `cell_reads`): every per-cell crossing is an in-place read of a filled table, and set calls never scale with rows |
| `screen_file_lends_filled_relations` | execute's per-file view as `ScreenFile`: `facts(a)` then `facts(b)` (which fills `b`) leaves `a`'s reader readable. A second `facts(a)` fills nothing. Neither call allocates per cell | earlier readers survive a later fill (the table contract's A5; screen sheet 5n) |

Never in a release build: `CountingStore` and `Crossings` live in execute’s private test support, and `dhat`
only as a `[dev-dependencies]` entry (tm-entries.md 6c).

Their tests.tsv rows:

| source_rev | source_path | test_name | destination_path | kind |
|---|---|---|---|---|
| - | - | `scan_allocates_nothing_per_cell` | crates/application/idiomatic-sh-ryo-execute/tests/allocations.rs | new |
| - | - | `scan_crossings_equal_the_cells_read` | crates/application/idiomatic-sh-ryo-execute/tests/crossings.rs | new |
| - | - | `screen_file_lends_filled_relations` | crates/application/idiomatic-sh-ryo-execute/src/domain/scanning/file_inputs/value_test.rs | new |

## 7. Perf gains it carries

Rows of `perf-gains.tsv` whose crate column names execute, then the three the brief marks at risk, then rows whose code
sits in `visit` though another crate owns them.

| Row | Gain (measured) | State | What in the draft keeps it |
|---|---|---|---|
| 6 | three drivers joined (LOSS: fastapi 0.941 -> 1.702 CPU-s, start-up 73.6 -> 295.5 ms) | live | No admission in this crate: `share` takes the admitted loads and `scan` takes `EnabledRules`; nothing here re-shapes a request. The double admission (SDK `admit`, `entry.rs:477`, then `Batch::admit`, `batch.rs:384`) is lint's and programs' to make one (mechanisms.md M48) |
| 9 | keep switch and parse cache removed (19.00 -> 16.61 s; 1,748 -> 1,479 MiB) | live | No keep flag and no cache in any signature; a file's tree, words and bytes are borrowed for one `scan` and gone at its end; the memory budget reaches the store's constructor, not this crate |
| 12 | fill on first use (not measured) | live | The crate's private `PlanInputs::fill` fills a relation whole the first time a step or the screen reads it, once per file (`NumberedFacts::fill_columns`, `named.rs:77`; `fills_are_complete`, `:91`); up front, between the screens, only what build 139 fills up front: every demanded relation when the language's fills are not complete, else the screen's `asked_first`, the relations the language never answers and the node tables (`check_session.rs:1209-1219`; decision 25). Open the filler with `write_filled`. Validate with filled(filler); initialize the map at the first whole symbol bind (decision 8) |
| 15 | several files through one operator start (slower, +0.894 CPU-s) | lost | Nothing to keep: `scan` is one file; the interface does not batch files |
| 18 | typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | live | `RuleAnswer::Rows { rows, words, partial }`, the store's packed answer rows, each typed row written once through `write_answers(&prepared, rows)`, each typed row written once (table decision 13, store decision 9), as build 139's typed rows (M1); handed up once in `FileAnswers`, no per-row callback (133's `FoundRows::found`). The writer receives each typed row and its AnswerLocation together; prepare the emit shape on first publication |
| 20 | One evaluator per worker over the merged plan | live | Before spread, share binds the admitted WorkerRules and prepares screens once per compatible load and target. |
| 38 | empty-run propagation (Django 16.28 -> 14.34) | live | Inside `Run::run` ("stops at the first empty gate"); this crate calls `run` per emitted root, never per step; a stop leaf fills its relation through this crate's `PlanInputs::fill`, the relation's one whole fill of the file, and finds no row (operators decision 11; build 139's `fill_len`, `fill_len.rs:24-30`) |
| 41 | known-empty before the step; per-node data flat at plan load (26.49 -> 18.14) | live | The flat per-node data is `PreparedProgram`'s (operators), built once; the known-empty test is in `run`; `scan` adds no per-step crossing |
| 47 | old engine stages 1-9 (228.6 -> 32.6) | lost | Its two ideas live on as rows 7 and 19, both kept (below and the screen sheet) |
| 8 | pack lowered once per request (888 -> 586 M instructions) | live, at risk | `scan` takes rule ordinals into one prepared set, never a plan per rule; nothing in `open` or `scan` lowers |
| D2 | named relations after screening | gate | Dagster Ruff suppression through noqa-ranges retains the 2.651 to 0.680 s gain; check Tastemaker rules that read the Rust named relation. |
| §2 | One lowering per load | shared plan | Fastapi admission 544,088,380 Ir; SharedSteps::append target zero, report split remainder; expansion::lets 272,001. Python start-up and one-worker CPU beyond noise. |
| 13 | Frozen preparations | shared | fastapi: 412 requirement bindings at one and six shards, prep 0.351 CPU-s at ten; requirement programs equal at one and ten. Absolute six-versus-one median Ir difference divided by the one-shard median must fit the matched one-shard self-pair floor. Measure wall10, cpu10 and heap10 separately on all eight. Beat each fresh floor on fastapi, Django, pandas and dagster; hold hono, vite, clap and ripgrep at their individual floors. |
| 7 | file-local rules leave the cross-file phase; inputs released after the last reader (dagster 26.13 -> 22.12; 1,245 -> 477 MiB) | live | `CrossFileSink::carry` is sent only what the plan's cut says crosses; file-local rules answer in `RuleAnswer` and send nothing. Eligible unrestricted crossings of several rules share one `CarriedBlock`, carried once per file, as build 139's shared `Rc<Block>` |
| 22 | columns and indexes once per file version (-5.6 s) | live | `scan` is called once per file version (aliases are lint's mapping); one shared frame serves unrestricted bindings; restricted bindings isolate their frames (`frame.get_or_insert_with`, `:1556`) |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | live | `scan` lends the file once (`reader.visit`, `:1621`); screen, fill and every rule read through that one lend |
| 37 | pools for columns and tables (-14 to -17%) | live | every store of the worker is made from the injected `StoreFactory::worker(share)` on its thread (the host buffers in `open`, each active graph's buffers at open) and `close` ends them on that worker, all drawing on the thread's one column pool; a table is made and released on one worker; no call hands the store in or out |
| 49 | requirement cache per prepared program and reader | live | lives in screen's prepared `Screens`; `scan` only reads it |
| 50, 51 | file versions shared by inode and content; absence known from the read | live | `ScanFile.read` is the corpus's `FileVersion` or `CorpusError`; `versions` and its `std::fs::read` leave this crate |
| 54 | `PoolBudget::for_workers` | live | the store's constructor (store sheet); `dispatch`'s call at `worker.rs:194` leaves |
| 39 | native reads as columns (django 16.29 -> 13.93 CPU-s) | live | every read in `scan` is static: `ScanEnv::Run: Run<Store>` and the store type fixed by the injected factory (`ScanWorkers::Store`), so a kernel reads cells through `Tables::Reader` and `ColumnRead::at` inlined, never `dyn`; a lent Symbol column is translated through the file's `WordMap` by the store, as build 139's word cache (mechanisms.md M13) |

**Where each gain's change lands.** Inside this crate alone: row 9 (`887a8531e7`: nothing of the keep switch or parse
cache is in a signature), row 22 (one unrestricted frame per file version), row 24 (one lend per file, inside `scan`),
row 12's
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
| the crate bench | `benches/performance.rs` | — | `scan_workers/share`, `scan_workers/open`, `scan_use_case/scan`, `screening_pass/pass` at N and 4N through the public `new` with the execute-local LocalOff; with the instruction counts by crate (`price-root-split.py`) the per-crate measures the gate has |

Where build 139 takes the two counts the event carries, once per visit after its files, in a product build:

```rust
/// Counts a visit's operator step runs; `ScanCounters::step_runs` carries it to lint's event.
clocks.node_runs += exec.stats.total_runs;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1651
/// Counts the distinct nodes a visit made, after its files; `ScanCounters::nodes_made` carries each file's new ones.
clocks.nodes_made += exec.made.iter().filter(|made| **made).count() as u64;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1652
```

## 9. Checks

IMPORTS: table, tree, symbols, relations, operators, plan, programs, screen, language, corpus, instrumentation
`measure` is imported because the crate's services take the injected kit `I:
instrumentation::Instruments` (PATTERN.md section 9).
CROSSED: per file

- Directions: `application` may import `domain` and `outbound`, and `screen` before `execute`: table, symbols,
  relations,
  operators, plan, programs and tree are domain; screen is the lower application crate; language and corpus are
  outbound. From `plan` it names the cut's `Crossing` (`StepCount` is operators'). It imports no `ryoql`, no `project`
  (project imports this crate:
  `CrossFileSink`, `PartialRead`, `RuleAnswer`, `ProjectTables`), no `scheduler` or `cache` (lint's), no `store` (tables
  stay generic, `S: Tables`). It imports `tree` for one concrete type used privately: the language's
  `TypedReader::visit(.., &mut ryo_tree::FileTree, ..)` writes the file's tree into a tree the caller hands in, and
  the scratch keeps one and reuses it for every file; and for `Locate` (`ScanEnv::Locate`).
- Same-layer imports: this crate imports `screen` and is imported by `project`, application -> application edges allowed
  when acyclic (decision 6; `check-graph.py`'s MAY).
- No layout word in a signature: answers are `S::Answers`; no `Vec<u64>`, `Box<[u64]>`, `cols`, `Rc<Table>`; no slot,
  no `World`, no `Run`, no `Batch`.
- Crossing frequency: `share` once per call; `open` and `close` once per worker; `scan` once per file version; the
  screening pass once per file; `Run::run` once per emitted root per file; the language's lend once per file; the ports
  once per distinct selected layout (ProjectTables) or relevant host table (HostTables). Nothing per row or per cell
  crosses this
  crate's boundary. The store type is fixed at compile time; the screen and the run are generic. The `dyn` left: the
  registered whole-file worker, `&dyn ProjectTables`, `&dyn HostTables` and `&dyn FileProject` (once per call or file),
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

1. **Does execute ask the language for the file, or take a file already opened?** execute asks: `ScanFile` carries
   identity and bytes; `scan` lends the file through the language's numbered lend Accepted. "one file" stays in one
   crate.

2. **When are the merged plan and screens prepared?** Before spread, share binds the admitted WorkerRules and prepares
   screens once per compatible load and target. Workers first-ask the remaining records under D1. Accepted. owner D7: "i
   thought we were aligning on moving the speed upgrades in right off the bat".

3. **Who gives a file its share of the cross-file data?** project, through `ProjectTables` Accepted. one crate builds
   that data once.

4. **The screen and the steps both fill a file's facts** two ports, one cache behind them, with a test that a relation
   is filled at most once per file Accepted. one fill per relation per file.

5. **What form do findings take on the worker?** the store's packed answer rows (`RuleAnswer::Rows { rows, words,
partial }`, made once per rule per file), as build 139 (M1); measured at the gate: row 18 on dagster, peak and
retained
   answer bytes no worse than build 139 (58,324,039 bytes) Made. row 18 rests on these rows.

6. **May same-layer crates import each other when acyclic?** yes: execute calls screen; project reads execute's output
   Accepted. the graph stays acyclic.

7. **Main's per-step counting interface** dropped; per-file counts kept in `ScanCounters`; main's two observer tests are
   not restated Accepted. nothing reads the per-step part.

8. **How many memory pools per worker?** one, lent back and forth between running a rule and filling facts; owned by
   operators' `FileBuffers`, whose stores on one worker all draw on its thread's one column pool (decision 22) Accepted.
   two pools would split the memory budget.

9. **Generic ports against `use-case-ports`' `Arc<dyn ..Port>`** generic ports, one environment `ScanUseCaseImpl<E:
   ScanEnv>` with the store factory in it Settled. a `dyn` per cell read costs about +0.7% on dagster (table spike); row
   39 rests on static reads.

10. **Build 133's work-allowance warning** not brought back; a later feature Accepted. no code exists on main or build 139.

11. **Three build 133 contracts with no fate** the per-file scan is `scan`, the text ids are the run dictionary's, the
    plan codec is dropped Accepted. each has one home.

12. **Build 133's scan and load scenarios** restate the 15 whose behaviour exists; 9 stay at build 133 (the two
    keyed-fill scenarios among them: fills are whole) Accepted. only behaviour that exists is tested.

13. **How host text is numbered** `open` lends lint's `HostTables::fill` the worker's dictionary mutably, beside a store
    writer Accepted. as build 139.

14. **May a port execute calls be lent the worker's dictionary and a store writer?** yes: `HostTables::fill` and
    `ProjectTables::file_tables`, within one call, never kept (PATTERN.md section 7) Accepted. as build 139 writes into
    the worker's run.

15. **How is a frontier addressed?** File, BindingPlace and RequestPlace identify the cut. CarrySource identifies the source
    language, reserved reasons and absent identity during pack. Made. structure; frontier.rs:182.

16. **How a binding refusal reaches lint** `FileRefusal::Unbound(BindingRefusal)`, the `RuleRefusal`'s sentence rendered
    once per worker Made. build 139 answers every file of the binding with its sentence; `RuleRefusal` is not `Clone`.

17. **How the screening pass reaches the language's lend** `ScreeningPass::pass<F>` borrows the concrete FactSource
    through FileLend inside the typed visit. Made. The scratch outlives the callback that screens and fills the file.

18. **Who says a file's project notes and manifest are wanted** lint, per file: `ScanFile.project: ProjectNotes` Made.
    build 139 decides per file from its project slots and the manifest names (check_session.rs:1075-1092).

19. **How workers share the one injected `Locate`** `ScanEnv::Locate: Locate + Clone + Send + Sync`; `open` clones it
    into each scratch Made. `Locate` takes `&mut self` and keeps one file's line starts.

20. **Who types answer rows and holds their words** execute: `typed`, `Layout` and the answer words (build 139's
    answer.rs:1-58, :268-340) move here; each `RuleAnswer::Rows` carries the worker's `AnswerWords`; the store packs
    cells, lint decodes through `AnswerWords::read` Made. store decision 9: `typed` reads the run's paths and texts,
    which are this crate's.

21. **How a named relation's partial read is carried** The relation field carries a catalog relation or a named relation.
    Made. Build 139 adds a named relation's raw reason to the rule's unknowns
    (check_session.rs:1514-1523), a catalog relation's through `unknown_message`.

22. **How many file buffers a worker keeps** one worker buffer set and seeded dictionary per compatible prepared load
and target, including unclaimed,
    opened from the injected factory beside its shared graph at worker open; `open`'s host buffers
    hold the request's host tables; every store of the worker draws on its thread's one column pool Made. a reading of
    the code (ledger L22): build 139 makes a fresh `Exec::new(&plan)` per reader visit (check_session.rs:990) over
    thread-local pools (finish.rs:155-185); one set across languages would mix node records of two plans.

23. **What does a homogeneous job select?** BindingPlace indexes the canonical load, ordinal, slice, actual host sources
    and layout. JobRules selects those places. Made. structure; replay/batch.rs:302.

24. **Which selections survive the file?** Cache Common demands by SelectionNumber. Discard each Individual demand at
    file end. Made. reading of check_session.rs:1048-1053.

25. **Which relations are filled before the checks screen** every demanded one when `FactSource::fills_are_complete`
    answers `Incomplete`; otherwise the screen's `asked_first`, those the language's `WalkEngine::coverage` answers
    `Absent` and the node tables; the rest on first read Made. a reading of the code: build 139's
    check_session.rs:1209-1219; the partial reads it records gate certification (:1231-1243, :1301).

26. **How a project read's failure reaches lint** `FileRefusal::Project(ProjectRefusal)`, the project's text, in
    `ScanError::ProjectTables` Made. structure: build 139 answers every rule of the file with that text (project.rs:219,
    :233; check_session.rs:1416-1420).

27. **Who numbers a crossing's output** this crate: a private `CrossingOutput`, numbered per worker and language by the
    moved `Registry::identify` where it binds the projections; no port names it Made. structure (ledger L75, L62): build
    139 numbers it beside the projection (contribution.rs:47-85, :88-135).

28. **Who supplies term conversion?** The edge passes Catalog, Terms, Openers and Instruments to new in that order.
Made. structure;
    constructor injection.

29. **Where is shared preparation measured?** Enter execute.share around owner preparation and freeze. Charge
    requirement creation only once across opens. Made. structure; upgrades.md §4.4.

30. **When are answer words assigned?** Type and validate every admitted candidate before deduplication. EveryRow
    retains duplicates; OnePerKey keeps the lexicographically first typed payload. Attach one AnswerWords per run. Made.
    reading of finish/session.rs:523-544.

31. **Who declares the two relations covered by D2?** Their languages declare named relations. Read survivors through
    named, retaining partials separately. Accepted. owner D2: "2. no fix it right now". Owner: "we dont want an
    engine built around rules we're benchmarking on".

32. **Which node records belong to the worker?** The worker completes context-dependent bindings at each node's first
    ask and keeps them across files. A bad pattern faults only in files reaching it. Section 4 shares the immutable
    recipes and compiled literals. Made. Reading of finish.rs:1220-1250, D1.

33. **Where do test doubles live?** Execute owns its mocks. All tests are private and exercise execute with local mocks.
    Accepted. Owner D8: "crates should be self contained" / "you can just mock the fixutr".

## 11. Not checked

BindingPlace indexes the canonical load, ordinal, slice, actual host sources and layout. JobRules selects those places.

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
Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables.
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
- Open seeds from the group's frozen dictionary, clones the locator and fills only referenced host tables.
- Lint decodes Rows through answer.words.read().
- FileInputs implements ScreenFile and exercises its cases locally. Build 139's `versions`
  grouping is lint's, with its test `one_path_seen_under_two_corpus_values_with_one_disk_identity_is_read_once`. M33's
  helper is `SpreadUseCase::spread` (scheduler). `ReaderPlan`'s code is programs' (`bind/service.rs`)
  and plan's (`logical`).
- Named relations: the owning languages declare both D2 relations. Read them through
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

Swappable parts injected through `new`: the screening pass: contents screen, fill, checks screen, publication of a
verified ExactCandidate
(M15).

Landing-gate lines (per-step points):

- `execute.scan` and its `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.
- The `execute.rule.*` points (per rule per file, the per-step class): +0.2% instructions or less against build 139 on
  fastapi and dagster, with InstrumentsOff.
- `execute.carry.gather` (per carried step): +0.2% instructions or less against build 139 on fastapi and dagster, with
  InstrumentsOff.
- The injected `ScreeningPass::pass` seam (per file, generic, never `dyn`): +0.2% instructions or less against build 139
  on fastapi and dagster, with InstrumentsOff.

The outer execute.scan.evaluation charges only at :1611; discard at :1420. Fill charges only at :1278.
Clock keys: build 139's printed clock keys this crate keeps (see the work order's OWNS) are filled only by the injected
run-counters adapter at this crate's points; no engine code reads a clock and this crate names no clock crate
(`no-local-timing`). Default and gate builds compose `InstrumentsOff`, so the keys print 0 there; real readings come
from
ryo-profile and the metered images (the metered main injects factory::on(TraceFile(..))), where the per-phase comparison
with
build 139 runs (profiling.md 1.7).

Kit and private services: the five crate-private unit services (`ScanningService`, `CarryingService`,
`CrossingOriginsService`, `CompletenessService`, `FileRelationsService`) take no kit (PATTERN.md section 9 rule 1);
`ScanUseCaseImpl` enters every point but the screening pass's around its calls into them, and `ScreeningPassService`
enters `execute.scan.contents`, `.fill`, `.checks`, `.publish`. The last four points (`.open.seeded`, `.open.tree`,
`.scan.clear`, `.scan.next_file`) are the once-per-worker and per-file calls of symbols and tree their specs assign to
the caller. The `ScreeningPass` and `ScreenedFile` lines sit
under PORTS.
