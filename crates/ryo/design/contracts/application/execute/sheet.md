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
/// Trait `ExecutionUseCase` at main interface.rs:82: the precursor on main.
pub trait ExecutionUseCase {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:82
/// Fn `execution` at main interface.rs:85: the precursor on main.
fn execution(  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:85
/// Enum `Observing` at main interface.rs:95: the precursor on main.
pub enum Observing<O: ?Sized> {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/interface.rs:95
/// Struct `ExecutionUseCaseImpl` at main use_case.rs:11: the precursor on main.
pub struct ExecutionUseCaseImpl;  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:11
/// Const `fn` at main use_case.rs:16: the precursor on main.
pub const fn new() -> Self {  @f4ae3bd802:crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case.rs:16
```

`execution(&self, program: &PreparedExecutionProgram, corpus: &[CorpusInput], observer: Observing<dyn ObserverPort>) ->
RequestExecution` (`interface.rs:85-90`). The handle it returns runs one file per call:

```rust
/// Trait `ProgramRequestExecutionPort` at main interface.rs:18: the precursor on main.
pub trait ProgramRequestExecutionPort {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:18
/// Fn `observations` at main interface.rs:25: the precursor on main.
fn observations<'a>(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:25
/// Fn `finish` at main interface.rs:31: the precursor on main.
fn finish(self)  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:31
/// Fn `run_file` at main interface.rs:37: the precursor on main.
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:37
/// Fn `project_phase` at main interface.rs:49: the precursor on main.
fn project_phase(&self) -> Result<ProjectPhase<'_>, OperatingError>;  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/interface.rs:49
/// Fn `begin` at main service.rs:123: the precursor on main.
pub fn begin(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:123
```

`run_file(&self, input: FileRunInput<'_>, symbols: &mut Symbols, capture: CaptureContext<'_>, facts: &mut dyn
FactsWorker) ->
FileRules` (`interface.rs:37-43`): one call per file, every rule of the file in rule order, answers back as one value.
That is
the shape this draft keeps. Its types:

```rust
/// Struct `CaptureContext` at main types.rs:42: the precursor on main.
pub struct CaptureContext<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:42
/// Struct `FileRunInput` at main types.rs:53: the precursor on main.
pub struct FileRunInput<'a> {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:53
/// Enum `FileStop` at main types.rs:102: the precursor on main.
pub enum FileStop {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:102
/// Enum `RuleAfter` at main types.rs:112: the precursor on main.
pub enum RuleAfter {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:112
/// Struct `RanRule` at main types.rs:133: the precursor on main.
pub struct RanRule {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:133
/// Enum `FileEnd` at main types.rs:143: the precursor on main.
pub enum FileEnd {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:143
/// Struct `FileRules` at main types.rs:153: the precursor on main.
pub struct FileRules {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/file_session/types.rs:153
/// Struct `Partial` at main types.rs:25: the precursor on main.
pub struct Partial {  @f4ae3bd802:crates/ryo/crates/execution_domain/src/domain/coverage/types.rs:25
```

What `run_file` is handed for the worker's rows (main's per-worker store, the thing `Tables` replaces):

```rust
/// Trait `FactsWorker` at main interface.rs:34: the precursor on main.
pub trait FactsWorker: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/outbound/facts/interface.rs:34
```

And the per-file driver in core, public only through its constructor:

```rust
/// Struct `FileAnalysis` at main service.rs:46: the precursor on main.
pub struct FileAnalysis {  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:46
/// Fn `new` at main service.rs:101: the precursor on main.
pub fn new(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:101
/// Fn `visit_file` at main service.rs:117: the precursor on main.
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
/// The statement at main service.rs:17: the precursor on main.
impl ProgramRequestExecutionPort for RequestExecution {  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:17
/// Fn `run_file` at main service.rs:43: the precursor on main.
fn run_file(  @f4ae3bd802:crates/ryo/crates/execution_runtime/src/application/file_dag/program/request_execution/service.rs:43
```

**Who calls it.** Product: one call site, core's evaluation step, reached per job from core's streaming:

```rust
/// The statement at main service.rs:112: the precursor on main.
let ran = visit.setting.services.run_file(  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/evaluation/service.rs:112
/// The statement at main service.rs:181: the precursor on main.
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
/// Fn `visit` at build 139 check_session.rs:864: build 139's code this crate takes over.
pub fn visit<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:864
/// Struct `ReaderState` at build 139 check_session.rs:844: build 139's code this crate takes over.
pub struct ReaderState {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:844
/// Struct `HeldFile` at build 139 check_session.rs:851: build 139's code this crate takes over.
pub struct HeldFile {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:851
/// Struct `Clock` at build 139 check_session.rs:146: build 139's code this crate takes over.
pub struct Clock {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:146
/// Struct `Source` at build 139 check_session.rs:180: build 139's code this crate takes over.
pub struct Source {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:180
```

What one `visit` does, by line range (read at the tip):

- once per shard (`:883-990`): interns the reader's words into the worker's `Run`, merges the screens, then for every
  binding
  calls `host(binding, &mut run)`, the requirement cache, `BoundRequirements::bind` (interning through `run.sym`),
  `bind`, and
  `merged.add`; then one shared plan and one evaluator for the shard:

```rust
/// The statement at build 139 check_session.rs:907: build 139's code this crate takes over.
let (scope, screen, positions) = state.screens.merged(parser, programs, program_of, &needed, cut_of);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:907
/// The statement at build 139 check_session.rs:966: build 139's code this crate takes over.
let requirements = Rc::new(BoundRequirements::bind(&clauses, &mut prerequisite_clauses, |word| run.sym(word)));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:966
/// The statement at build 139 check_session.rs:979: build 139's code this crate takes over.
let mut b = bind(&mut registry, program, parser, &mut run, tables,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:979
/// The statement at build 139 check_session.rs:989: build 139's code this crate takes over.
let (plan, supplied) = merged.finish();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:989
/// The statement at build 139 check_session.rs:990: build 139's code this crate takes over.
let mut exec = Exec::new(&plan);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:990
/// Fn `bind` at build 139 check_session.rs:601: build 139's code this crate takes over.
pub fn bind<'p, L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:601
/// Struct `Bound` at build 139 check_session.rs:579: build 139's code this crate takes over.
pub struct Bound<'p> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:579
/// Struct `Bindings` at build 139 check_session.rs:550: build 139's code this crate takes over.
pub struct Bindings<'p> { index: Vec<usize>, entries: Vec<Result<Bound<'p>>> }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:550
/// Struct `ReaderPlan` at build 139 shared.rs:10: build 139's code this crate takes over.
pub struct ReaderPlan {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:10
/// Fn `finish` at build 139 shared.rs:75: build 139's code this crate takes over.
pub fn finish(mut self) -> (Rc<Plan>, rustc_hash::FxHashMap<String, Rc<Table>>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/shared.rs:75
```

- per path group (`:996-1006`): reads the bytes itself, with `std::fs::read`, one read per inode and content:

```rust
/// Fn `versions` at build 139 check_session.rs:726: build 139's code this crate takes over.
pub fn versions<'s>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:726
/// Struct `Version` at build 139 check_session.rs:707: build 139's code this crate takes over.
pub struct Version<'s> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:707
/// Struct `ReadFailed` at build 139 check_session.rs:718: build 139's code this crate takes over.
pub struct ReadFailed {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:718
```

- per file version (`:1009-1645`): computes the file's demand, builds the parse request, opens the language's numbered
  reader
  once per worker and asks it to lend the file; everything else runs inside the language's callback, because the tree
  lives
  only there:

```rust
/// The statement at build 139 check_session.rs:1095: build 139's code this crate takes over.
let mut consume = |loan: Option<(l::NumberedFile<'_>, &mut l::Symbols)>| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1095
/// The statement at build 139 check_session.rs:1618: build 139's code this crate takes over.
let reader = numbered_reader.get_or_insert_with(|| supplier.open());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1618
/// The statement at build 139 check_session.rs:1621: build 139's code this crate takes over.
reader.visit(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621
/// The statement at build 139 check_session.rs:1628: build 139's code this crate takes over.
assert!(!called, "a file version was supplied twice");  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1628
```

  Inside: the content screen (`:1175`), fill of the facts the surviving programs read (`:1223`, `packet.index` `:1275`),
  the
  bound-proof screen (`:1286`) which may answer a rule outright (`:1305`), named tables (`:1321-1361`), the line-count
  host
  table (`:1375-1390`), project-layout tables (`:1392-1430`), then per active rule either a closed contribution into the
  cross-file `World` or a file-only evaluation:

```rust
/// The statement at build 139 check_session.rs:1175: build 139's code this crate takes over.
&& contents.excludes(b.test, &b.requirements, |out| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175
/// The statement at build 139 check_session.rs:1223: build 139's code this crate takes over.
let filled = packet.fill_numbered(supplier, &missing, fact_words.as_deref_mut().expect("file word dictionary"));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1223
/// The statement at build 139 check_session.rs:1286: build 139's code this crate takes over.
screen.exclude(&positions, &mut active, &mut bound, &mut run, tree, provider.projects_words.then_some(provider.text.as_slice()), &distinct, &held.literals, patterns, &mut held.proof_atoms,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1286
/// The statement at build 139 check_session.rs:1544: build 139's code this crate takes over.
let version = version.get_or_init(|| {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1544
/// The statement at build 139 check_session.rs:1547: build 139's code this crate takes over.
let make_frame = || finish::session::frame(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1547
/// The statement at build 139 check_session.rs:1563: build 139's code this crate takes over.
let value = shared.as_mut().expect("project output was bound").contribute(b, &mut exec, current, &mut run, id.0, &mut facts_view, cut,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1563
/// The statement at build 139 check_session.rs:1590: build 139's code this crate takes over.
let value = finish::session::pair(&mut exec, current, &mut run, &mut facts_view, b.plan, binding, &b.slots, &local_coverage);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1590
/// The statement at build 139 check_session.rs:1526: build 139's code this crate takes over.
world.insert_empty(slot, &source.path, b, &mut run, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1526
/// Fn `frame` at build 139 session.rs:398: build 139's code this crate takes over.
pub fn frame<'a, 't>(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:398
/// Fn `pair` at build 139 session.rs:412: build 139's code this crate takes over.
pub fn pair(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:412
/// Fn `covered_empty` at build 139 session.rs:447: build 139's code this crate takes over.
pub fn covered_empty(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:447
/// Fn `reachable_partials` at build 139 session.rs:457: build 139's code this crate takes over.
pub fn reachable_partials(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:457
/// Fn `publish_locations` at build 139 session.rs:546: build 139's code this crate takes over.
pub fn publish_locations(  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:546
```

- answers go into slots, per (request, file) pair, located with the lent tree:

```rust
/// Fn `set` at build 139 report_slots.rs:67: build 139's code this crate takes over.
pub fn set(&mut self, slot: usize, answer: Answer) {  @2a207464c:crates/ryo/crates/executor/src/check_session/report_slots.rs:67
/// Fn `locate` at build 139 answer.rs:199: build 139's code this crate takes over.
pub fn locate(&mut self, path: &str, tree: Option<&crate::languages::NodeTable>, bytes: &[u8], coordinates: &mut crate::languages::contract::FindingCoordinates) -> Result<(), crate::check_session::refusal::Refusal> {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:199
/// Struct `Reported` at build 139 report.rs:6: build 139's code this crate takes over.
pub struct Reported {  @2a207464c:crates/ryo/crates/executor/src/finish/answer/report.rs:6
/// Struct `Row` at build 139 answer.rs:101: build 139's code this crate takes over.
pub struct Row {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:101
/// Struct `Words` at build 139 answer.rs:18: build 139's code this crate takes over.
pub struct Words {  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:18
```

- failures, per slot, as one enum that mixes load-time and run-time causes:

```rust
/// Enum `Refusal` at build 139 refusal.rs:7: build 139's code this crate takes over.
pub enum Refusal {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:7
/// Enum `ProviderFault` at build 139 refusal.rs:77: build 139's code this crate takes over.
pub enum ProviderFault {  @2a207464c:crates/ryo/crates/executor/src/check_session/refusal.rs:77
/// The statement at build 139 check_session.rs:1607: build 139's code this crate takes over.
answers.set(slot, Err("a relation filled on first use was not a complete answer".into()));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1607
/// The statement at build 139 check_session.rs:1642: build 139's code this crate takes over.
|| "provider did not deliver exactly one numbered file".to_owned(), |e| e.to_string());  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1642
```

- fill on first use: the file's lazy fact reader is the executor's own `Provider` implementation:

```rust
/// Struct `Lazy` at build 139 packet.rs:35: build 139's code this crate takes over.
pub struct Lazy<'a, 'd> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:35
/// Struct `Packet` at build 139 packet.rs:153: build 139's code this crate takes over.
pub struct Packet {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:153
/// The statement at build 139 packet.rs:471: build 139's code this crate takes over.
impl finish::Provider for View<'_, '_, '_> {  @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:471
```

- I/O inside the engine, besides `versions`: the executable bit is a `std::fs::metadata` per file:

```rust
/// Fn `executable` at build 139 host_columns.rs:14: build 139's code this crate takes over.
pub fn executable(path: &Path) -> std::io::Result<bool> {  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:14
/// The statement at build 139 host_columns.rs:28: build 139's code this crate takes over.
let path = format!("{}/{}", run.root_dir, run.paths[file]);  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:28
```

**Callers.** One chain: the SDK's `execute_round` -> `Batch::epoch_with_store` / `epoch` -> `read_pending` -> `dispatch`
->
`visit` (twice in `dispatch`: inline for one shard, through `jobs::run` for many):

```rust
/// Fn `execute_round` at build 139 entry.rs:37: build 139's code this crate takes over.
pub(crate) fn execute_round(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:37
/// The statement at build 139 entry.rs:392: build 139's code this crate takes over.
self.batch.epoch_with_store(&self.languages, &mut self.state, Some(store));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:392
/// Fn `epoch_with_store` at build 139 batch.rs:475: build 139's code this crate takes over.
pub fn epoch_with_store<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:475
/// Fn `read_pending` at build 139 batch.rs:561: build 139's code this crate takes over.
pub fn read_pending<L: session::source::Source>(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:561
/// The statement at build 139 batch.rs:604: build 139's code this crate takes over.
session::worker::dispatch(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:604
/// Fn `dispatch` at build 139 worker.rs:55: build 139's code this crate takes over.
pub fn dispatch<L: FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:55
/// The statement at build 139 worker.rs:85: build 139's code this crate takes over.
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:85
/// The statement at build 139 worker.rs:149: build 139's code this crate takes over.
visit(  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:149
/// The statement at build 139 worker.rs:193: build 139's code this crate takes over.
let (results, children) = jobs::run(&shards, |shard| {  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:193
/// The statement at build 139 worker.rs:194: build 139's code this crate takes over.
let _budget = finish::PoolBudget::for_workers(shards.len());  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:194
/// The statement at build 139 worker.rs:236: build 139's code this crate takes over.
world.receive(transfers, sources);  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:236
/// Fn `run` at build 139 jobs.rs:5: build 139's code this crate takes over.
pub fn run<I, T, F>(jobs: I, work: F) -> (Vec<T>, f64)  @2a207464c:crates/ryo/crates/executor/src/check_session/jobs.rs:5
```

Files per crate that reach the concept: executor 3 (`replay/batch.rs`, `worker.rs`, `replay.rs:225` for the command
line's
replay), sdk 1 (`session/entry.rs`). The SDK also reads the shard's counters to emit the event the benchmarks read:

```rust
/// The statement at build 139 entry.rs:405: build 139's code this crate takes over.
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

The listing has 85 public lines (53 USE CASES, 15 PORTS, 17 FACTORIES) plus the private lines under NO LONGER PUBLIC,
against 29 public items on main (plus 75 re-exports) and about 205 on build 139. It uses the names of domain/programs
(`Programs`, `BoundPrograms`, `Bind`, `CrossingOutput`, `LinkedLanguage`), domain/operators (`RuleOrdinal`, `Run`,
`StepCount`, `HostedNumber`, `OperatorFault`), application/screen (`ScreenUseCase`, `PrepareScreensUseCase`,
`ScreenFile`, `ScreenLanguage`) and application/project, which implements this crate's `CrossFileSink` and
`ProjectTables`.

### 5a. The claim it starts from, checked

Appendix A 3.9 sketched `ScanUseCase::scan(&self, programs, enabled, file: FileFacts<'_>, scratch, out) ->
Result<ScanCounters, ScanError>` and `FileAnswers<S> { rows, carried, notices }`, with the screen, the run and the store
handed in. Checked against the code:

- **Right:** one crossing per file; answers as one value per file, not 133's per-row callback; generic over the store;
  the
  screen and the run handed in. 133's names are real:

```rust
/// Trait `ScanUseCase` at build 133 interface.rs:24: the evidence the drafted contract is checked against.
pub trait ScanUseCase: Send + Sync {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:24
/// Fn `scan` at build 133 interface.rs:32: the evidence the drafted contract is checked against.
fn scan(  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/interface.rs:32
/// Trait `FoundRows` at build 133 types.rs:30: the evidence the drafted contract is checked against.
pub trait FoundRows {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:30
/// Struct `ScanScratch` at build 133 types.rs:41: the evidence the drafted contract is checked against.
pub struct ScanScratch(pub(crate) ScratchEngine);  @f0219b3b3:crates/ryo/crates/engine/src/domain/scratch/types.rs:41
/// Fn `state_for` at build 133 interface.rs:56: the evidence the drafted contract is checked against.
fn state_for(&self, programs: &Programs) -> ScanScratch;  @f0219b3b3:crates/ryo/crates/execution_runtime/src/outbound/engine/interface.rs:56
```

- **`FileFacts` is not what a language hands the engine on build 139.** The language crate adapts every walk into the
  numbered visit before the engine sees it (`walk/numbered.rs:1`), and the executor never names `ryo_language`'s
  `FileFacts` (its own `fact_view::FileFacts` is a different trait, `finish/fact_view.rs:172`). The live hand-off is the
  numbered lend: the engine opens the language's reader once per worker and the language calls back once per file with a
  `NumberedFile` that lives only for that callback:

```rust
/// Struct `FileFacts` at build 139 types.rs:35: the evidence the drafted contract is checked against.
pub struct FileFacts<'f> {  @2a207464c:crates/ryo/crates/language/src/domain/facts/types.rs:35
/// The module's doc line at build 139 numbered.rs:1: the evidence the drafted contract is checked against.
//! The one adapter from a language's walk to the numbered visit the one-path driver consumes: every language that implements  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/walk/numbered.rs:1
/// Trait `FileFacts` at build 139 fact_view.rs:172: the evidence the drafted contract is checked against.
pub trait FileFacts {  @2a207464c:crates/ryo/crates/executor/src/finish/fact_view.rs:172
/// Struct `NumberedFile` at build 139 named.rs:53: the evidence the drafted contract is checked against.
pub struct NumberedFile<'a> {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:53
/// Trait `NumberedVisit` at build 139 named.rs:139: the evidence the drafted contract is checked against.
pub trait NumberedVisit: Send + Sync {  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:139
/// Fn `open` at build 139 named.rs:151: the evidence the drafted contract is checked against.
fn open(&self) -> Box<dyn NumberedReader + '_>;  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:151
/// Fn `visit` at build 139 named.rs:161: the evidence the drafted contract is checked against.
fn visit(&mut self, request: super::types::ParseRequest<'_>,  @2a207464c:crates/ryo/crates/language/src/inbound/use_cases/parse/named.rs:161
```

  So `scan` takes the file's identity and bytes and does the lend itself (decision 1).

- **Programs, screens and languages are per worker, not per file**: they go to `share` and `open` (decision 2).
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
    /// Opens one worker on its thread and returns its scratch.
    fn open<'s, 'p>(&self, shared: &'s Self::Shared<'p>, share: WorkerShare) -> ScanScratch<'s, Self::Store>;
}
```

- `share` takes the request's inputs once per call, before lint spreads the jobs; it binds nothing
  (`ScanUseCaseImpl<E>::Shared<'p> = ScanInputs<'p>`). It is the seam for a later frozen set (row 13, levers.md L7):
  `Shared` can then hold the bound programs, the screens and a frozen call-level dictionary with no listing line
  changed.
- `open` is 133's `state_for`, once per worker on its thread, for every language of the load (a worker has one store,
  one
  `FileBuffers` over the whole merged plan and one dictionary). As build 139's visit set-up (`check_session.rs:883-991`;
  M8, M12, M14), it: makes the worker's store from the injected factory (`E::Stores::worker(share)`, owned by operators'
  `FileBuffers::open(&stores, share)`); seeds the worker's dictionary (`Dictionary::seeded(programs.symbols())`, M12);
  binds through `E::Bind` once per language of `ScanInputs.languages` (`BindLanguage::Claimed(linked)`) and once for
  unclaimed files (`BindLanguage::Unclaimed`), over `ScanInputs.rules` (build 139's `needed` bindings,
  `check_session.rs:897-905`), interning into the worker's dictionary, and keeps each `BoundPrograms` (its merged
  program
  and `StepNodes`); prepares each language's screens with `prepare_screens(programs, &bound,
  ScreenTarget::Claimed(&language.screen), &mut dictionary)` and the unclaimed ones with `ScreenTarget::Unclaimed`;
  makes
  each request's host tables (section 5r); makes one reused `ryo_tree::FileTree` and the prepared shapes of each rule's
  answer. Each language's numbered reader is opened on its first file (`:1618`). The scratch is not `Send` (each
  language's `Box<dyn NumberedReader>`, the thread's store).
- `scan` is one file, start to end: work out what the enabled rules read (the worker's `BoundPrograms::reads` for the
  file's language) and the screen's `Screens::asked_first`; ask the language to lend the file once; inside the lend run
  the
  injected `ScreeningPass` (screen's `contents`, the fill, screen's `checks`, the publish of `Answered`: M15); fill on
  first use; run each surviving rule's emitted root (`BoundPrograms::emit(rule).node`) through `Run::run` over one
  `FileBuffers`; turn an `Answered` verdict's located nodes into rows (build 139's `publish_locations`); read
  project-layout tables through `ProjectTables`; locate rows while the tree is lent; write `findings`, and send what
  crosses to `cross_file` during the same lend. The language fill, `named` and `render` are handed the visit's
  `NumberedFile.fact_words` (build 139's `fact_words`, `check_session.rs:1223`); the operators' `FileResources.words`
  stay
  the worker's. The language's per-file `Symbols` are cleared per file (`:1617`). `FileBuffers::ended` once per file.
- `close` ends the worker on its thread, so its tables are released into the pool of the worker that made them (row 37).

### 5c. What `share` and `scan` take

- `ScanInputs<'p> { programs, rules, languages, paths, hosted }`. `programs: &Programs` is domain/programs' loaded set;
  `rules` the rules the worker's files enable; `languages: &[ScanLanguage { connection, linked, screen }]` every linked
  language in the load's order (`languages[n]` is `LanguageNumber` n): its connection, programs' `LinkedLanguage` for
  `BindLanguage::Claimed`, and the `ScreenLanguage` screen prepares from; `paths[f]` is the path of the run's `FileId`
  f,
  which a kernel reads for a `File` cell through `Resources::path` (build 139's shared `run.paths`,
  `host_columns.rs:28`);
  `hosted` each request's `HostTables`. They replace `visit`'s parameters `parser`, `reader_id`, `programs`,
  `program_of`,
  `contracts`, `cut_of` and its `state.screens`.
- `ScanFile<'f> { file, path, language, read, rules, naming, observe, project_tables }`, per file, because one worker
  may
  scan files of several requests and languages. `language: FileLanguage` is `Claimed(LanguageNumber)` or `Unclaimed`
  (build 139's `Source.reader`). `file: FileId` and `path: SourcePath` are the run's number and the path a rule reads.
  `read: Result<&FileVersion, &CorpusError>` is the corpus's file version (bytes, content key, stamp and the executable
  permission) or why it could not be read ("missing" told apart from "unreadable", build 139's `ReadFailed { reason,
  missing }`); a failed read is still scanned as a host-only file (`:761-769`). `rules: EnabledRules` are the rules that
  apply to this file, each with `syntax: SyntaxGate` (build 139's `Program.accepted_only`), `rows: RowKeeping` (build
  139's `every_row`: without it `query run` loses rows that share a rule, subject and key) and `request: RequestPlace`
  (one scan serves every request listing the file; `PlanInputs::hosted` reads that request's host tables):

```rust
/// Field `every_row` at build 139 query.rs:44: the build 139 code this part of the contract replaces.
pub every_row: bool,  @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:44
/// The statement at build 139 session.rs:534: the build 139 code this part of the contract replaces.
if table.n == 1 || every_row { rows.push(row); } else { keep_finding(&mut seen, row); }  @2a207464c:crates/ryo/crates/executor/src/finish/session.rs:534
```

  `naming: LanguageNaming` is the language's word for build 139's `reader.explicit(source.reader.is_some())` (`:1620`).
  `observe: &dyn FileProject` is the root's repository view the language may consult while the file is lent (build 139's
  `source.environment`); always handed, and a language that reads no repository state never calls it (build 139 leaves
  it
  out only for a file whose language does not `uses_project`, `source.rs:66`; every request is given an authority).
  `project_tables: &dyn ProjectTables` is the request's project population, lent per file (decision 3), asked only for a
  rule whose input is `InputSource::Project` (build 139's `has_layout` and `bound.layout` test):

```rust
/// The statement at build 139 check_session.rs:1392: the build 139 code this part of the contract replaces.
if has_layout {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1392
/// Fn `takes_environment` at build 139 source.rs:66: the build 139 code this part of the contract replaces.
pub fn takes_environment<L: Source>(languages: &[L], reader: Option<&str>, path: &str) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/source.rs:66
/// Field `repository` at build 139 entry.rs:691: the build 139 code this part of the contract replaces.
repository: Some(authority.clone()),  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:691
```

  Nothing is an `Option` (owner: "optional is moronic"): every part is always handed and called only when needed.

### 5d. What `scan` hands up

`FileAnswers<S> { rules }`, one per file, reused across files (`clear`), and the `CrossFileSink` handed to `scan`:

- `rules: Vec<RuleOutcome<S>>`: per enabled rule, `Rows { rows: S::Answers, partial }` (the store's packed answer rows,
  made once per rule per file by `Tables::answers` from the located table: build 139's `Row { layout, words, place }`
  per
  kept row, M1), `Empty { partial }` (most rule runs answer nothing) or `Refused(FileRefusal)`. `partial:
  Vec<PartialRead>` is build 139's per-answer "unknowns". The located table's columns are the emit's
  (`PreparedProgram::shape(emit.node)`) followed by two `CellKind::Number` columns, the finding's line and column (build
  139's `Row.place`), written with `gather` over the emit node's rows and one `TableWrite::column` per place column,
  reading through column cursors, never `cell` per cell (the table spike's lesson, spike.md F8/F9):

```rust
/// Field `place` at build 139 answer.rs:104: the build 139 code this part of the contract replaces.
pub place: (u32, u32),  @2a207464c:crates/ryo/crates/executor/src/finish/answer.rs:104
```

- `CrossFileSink<S> { rows, none, notes, manifest }`, implemented by project's per-worker hand-over. `rows(file,
  crossing, S::Packed, partial)`: the crossing packed by this crate (`FileBuffers::pack`, build 139's `World::carry`,
  M3), once per distinct `CrossingOutput` of the file's cut rules (`BoundPrograms::crossings`), so equal crossings of
  several rules are sent once, as build 139's `registry.identify`; only the columns the plan's cut says cross.
  `none(file, crossing, partial)`: proved no rows for that crossing (build 139's `world.insert_empty`). `notes(file,
  bytes)`: the language's project notes, sent even when no rule runs on the file; `manifest(file, text)`: the file is a
  manifest (both build 139's `project::Contribution`, `project.rs:277`). A file with nothing crossing calls none of
  them.

```rust
/// The statement at build 139 check_session.rs:676: the build 139 code this part of the contract replaces.
let outputs = registry.identify(&projections, cut);  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:676
```

- `ScanScratch::symbols` lends the worker's dictionary so lint decodes answer words; answer `Symbol` cells are numbered
  in
  the worker's dictionary, one per worker and never cleared; what lint keeps of a finding goes into symbols decision 5's
  small kept dictionary, which replaces build 139's `Arc<RwLock<answer::Words>>`. No call lends the store.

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
/// Fn `slice` at build 139 project.rs:159: the build 139 code this part of the contract replaces.
pub fn slice(&self, run: &mut finish::Run, aliases: &[(l::Relation, String)], path: &str, file: l::FileId, read: Option<&FileRead>) -> Vec<(String, Rc<Table>)> {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:159
/// Fn `read_file` at build 139 project.rs:196: the build 139 code this part of the contract replaces.
pub fn read_file<L: super::FileSource>(  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:196
```

- `HostTables { shapes, fill }`: section 5r.
- `FileRefusal { Operator(OperatorFault), Provider { relation, fault }, Relation { relation, cause }, IncompleteFill,
  InputWithheld
  { file }, OverBudget }`: one rule's failure in one file. `InputWithheld` and `OverBudget` are the
  cross-file refusals project answers through `RuleAnswer::Refused` (main's `PhaseStop::Frontiers` and build 139's
  `Inputs::Withheld`; main's `CrossFileError::Budget`, project decision 5). It is build 139's `Refusal` minus
  `MissingParameter`, `UnknownKind`, `UnknownRelation` (decided when rules load: domain/programs' `RuleRefusal`) and
  minus
  `Other(String)` (typed here, or the operators' `OperatorFault`). `ProviderFault` is build 139's four variants.
  `Relation.relation` is a `RelationName`: the refused relation is a named (declared) one, keyed by its schema's name:

```rust
/// Variant `Err` at build 139 check_session.rs:1354: the build 139 code this part of the contract replaces.
Err(error) => { named_errors.insert(schema.name, error.into()); }  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1354
```

- `ScanError { NotDelivered, Walk(WalkError), ProjectTables(FileRefusal) }`: what stops the whole file; every enabled
  rule of the file is then answered with it by the caller, as build 139 does (`:1640-1644`, `:1416-1420`). 133's
  `ScanError` variants were one rule's faults; they are `FileRefusal` here.

```rust
/// Enum `ScanError` at build 133 errors.rs:22: the build 139 code this part of the contract replaces.
pub enum ScanError {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/errors.rs:22
/// Struct `PartialCause` at build 139 types.rs:8: the build 139 code this part of the contract replaces.
pub struct PartialCause(pub Box<str>);  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:8
/// Struct `ReadInPart` at build 139 types.rs:44: the build 139 code this part of the contract replaces.
pub struct ReadInPart {  @2a207464c:crates/ryo/crates/values/src/domain/stored_facts/types.rs:44
```

- `ScanCounters`: build 139's per-file `Clock` counts without its timings: six `RuleCount`s, `step_runs` and
  `nodes_made`
  (plan's `StepCount`, read from `FileBuffers::counts` before `ended()`, what lint sums into the `ryo::node_counters`
  event), `distinct_pairs`, `literal_positions`, `visit_projects`. `ScanScratch::open_counters` gives the per-worker
  `requirement_bindings` and `requirement_programs`. No engine code reads a clock: build 139's clock keys (`ScanClocks`:
  `read_parse`, `screen`, `evaluate`, `bound_proofs`) are filled only by the injected run-counters adapter
  (`InstrumentsRunCountersAdapter`) at this crate's points; default and gate builds compose `InstrumentsOff`, so they
  print
  0 there; ryo-profile and the metered images carry real readings. No `bench-hooks` feature, no `cpu-time` dependency.

```rust
/// Struct `ScanCounters` at build 133 types.rs:172: the build 139 code this part of the contract replaces.
pub struct ScanCounters {  @f0219b3b3:crates/ryo/crates/engine/src/domain/findings/types.rs:172
```

### 5f. How it is built

`ScanUseCaseImpl::<E: ScanEnv>::new(pass, run, stores, bind, prepare, locate, kit)`: seven collaborators, one
environment
(form B), every one a generic parameter, so no hot call goes through `dyn`. 133's took a pattern port, which the
operators sheet removes:

```rust
/// Struct `ScanUseCaseImpl` at build 133 use_case.rs:35: the build 139 code this part of the contract replaces.
pub struct ScanUseCaseImpl {  @f0219b3b3:crates/ryo/crates/engine/src/inbound/use_cases/scan/use_case.rs:35
/// Fn `new` at build 133 use_case.rs:61: the build 139 code this part of the contract replaces.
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
buffers' `prepare`/`write`; the scratch reads, packs, answers and releases through `FileBuffers::{read, pack, answers,
population, release}` (`FileBuffers::store` is private to operators; decision 8). The screen's `&self` port is served
from the same cache, once per relation, never per cell, as build 139 fills through a `RefCell` around the language's
supplier (`lazy.supplier.borrow_mut().fill_columns(..)`, `packet.rs:251`); its `words`, `rows_known` and `any_word`
answer screen's `PositionWords`, `RowsKnown` and `WordScan`. The file's word map: `file_inputs/value.rs` builds one
`ryo_table::WordMap` per file from packet.rs:104-120 (`WordMap::new(base run numbers, base count)` then `own` per file
word, through `Dictionary::base`, `FrozenDictionary::same` and the run dictionary's `Intern::intern`; it keeps
`base_word_sym` and the previous base, build 139's `fact_word_base`) and opens the language fill's writer with
`FileBuffers::write_filled(&prepared, rows, &map)`; the store translates.

### 5g. What is not public, and the counts

| Side | Public items in the concept | In the draft |
|---|---|---|
| main f4ae3bd802 | 29 (execution 5, execution_runtime 22, core 2) + 75 re-exports | all go; `run_file` -> `scan`, `begin` -> `open` |
| build 133 f0219b3b3 | `ScanUseCase`, `scan`, `FoundRows` (2 methods), `FoundTarget`, `FoundCells`, `ScanCounters`, `ScanScratch`, `ScanError`, `WorkNotice`, `EnginePort::{state_for, measuring_state_for, ledger, scan}` | 4 names carried (`ScanUseCase`, `ScanScratch`, `ScanCounters`, `ScanError`), all changed |
| build 139 2a207464c | about 205 in 19 files | none public; listed in api.txt `# NO LONGER PUBLIC` |
| drafted | 85 public lines | — |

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

Every line obeys the rules of tm-rules.md that reach this crate (`crate-execute`, `nu-hex-execute`, `idiomatic-rust`;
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
  dagster for that (domain/table/spike.md:112), and perf row 39 (native reads as columns, django 16.29 -> 13.93 CPU-s)
  rests on static per-cell reads.

**Files.**

- `src/lib.rs`: `pub mod inbound; pub mod domain;` and the flat re-exports of the types and errors (no use case).
- `src/inbound/use_cases.rs`: `pub mod scan;`; `src/inbound/use_cases/scan.rs`.
- `src/inbound/use_cases/scan/interface.rs`: `ScanUseCase`. `scan/use_case.rs`: `ScanUseCaseImpl` (and its `new`).
  `scan/use_case_test.rs`.
- `src/inbound/use_cases/scan/types.rs`: `ProjectTables`, `CrossFileSink`, `HostTables` (value traits), `ScanInputs`,
  `ScanLanguage`, `EnabledRule`, `EnabledRules`, `FileLanguage`, `LanguageNumber`, `RequestPlace`, `ScanFile`,
  `SyntaxGate`, `RowKeeping`, `ScanCounters`, `RuleCount`, `OpenCounters`. `scan/errors.rs`: `ScanError`.
  `scan/fixtures/fake.rs`: a recording `CrossFileSink`, fixed `ProjectTables` and a recording `HostTables` for the
  tests; `scan/fixtures/contract.rs`: the `ProjectTables`, `CrossFileSink` and `HostTables` cases.
- `src/domain/scanning.rs` (mod lines), `scanning/interface.rs`: `Scanning` (nu-hex 0.4.0, concept 0.2.0, PATTERN.md);
  `scanning/service.rs` (+ `service_test.rs`): `ScanningService` and `impl Scanning for ScanningService`, plus the
  impls of `ryo_operators::PlanInputs`, `ryo_operators::Resources` and `ryo_screen::ScreenFile` for the per-file
  fill-on-first-use value `FileInputs` (crate-private); `scanning/types.rs`: `RuleAnswer`, `RuleOutcome`,
  `PartialRead`, `PartialCause`, `ProviderFault`, `ExecutePoint`; values `scanning/scan_scratch.rs` +
  `scan_scratch/value.rs` + `scan_scratch/value_test.rs` (`ScanScratch`), the same for `file_answers` (`FileAnswers`)
  and `file_inputs` (`FileInputs`); `scanning/errors.rs`: `FileRefusal`.
- Five crate-private concepts, each `src/domain/<concept>.rs` (mod lines) + `<concept>/interface.rs` (one
  `pub(crate)` trait named for the directory) + `<concept>/service.rs` (its `<Dir>Service`, the build 139 code moved
  as it is) + `service_test.rs`, so no moved file is over the file-length rule: `screening_pass/` (`ScreeningPass`:
  check_session.rs 1009-1178 and 1184-1368, the screen passes and the fill between them, M15; `scan/use_case.rs` keeps
  1369-1645); `carrying/` (`Carrying`: session.rs 573-626, frontier.rs 10-185, certificate.rs); `crossing_origins/`
  (`CrossingOrigins`: demand.rs 408-540, contribution.rs 321-414); `completeness/` (`Completeness`: completeness.rs,
  coverage/service.rs, trust/service.rs, session.rs 302-397, and the value `src/domain/completeness/relation_read.rs`
  - `src/domain/completeness/relation_read/value.rs` + `src/domain/completeness/relation_read/value_test.rs`);
  `file_relations/` (`FileRelations`: named.rs 61-119, refusal.rs 102-140, finish/host.rs, session.rs 398-472).
  `scanning/service.rs` keeps the publishing (session.rs 285-301, 473-572; answer.rs 59-100, 199-231, 261-267) and
  calls the five. The value `file_inputs` splits in two: `scanning/file_inputs/value.rs` (packet.rs 1-156, 158-225,
  the fill on first use) and `scanning/file_columns.rs` + `scanning/file_columns/value.rs` (packet.rs 241-595,
  reader.rs, host_columns.rs).
- The file's word map: `file_inputs/value.rs` builds one `ryo_table::WordMap` per file from packet.rs:104-120
  (`WordMap::new(base run numbers, base count)` then `own` per file word, through `Dictionary::base`,
  `FrozenDictionary::same` and the run dictionary's `Intern::intern`; it keeps `base_word_sym` and the previous base,
  build 139's `fact_word_base`) and opens the language fill's writer with `FileBuffers::write_filled(&prepared, rows,
  &map)`; the store translates. The store owns the per-file translation; execute makes the map.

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
  RecordingStores`), as the DI prototype's `TestEnv` (di-prototype.md section 3).
- **The factory opens the worker.** `ScanWorkers::open` makes the worker's store (`E::Stores::worker(share)`), its
  `FileBuffers` and its dictionary into the scratch on the worker's thread; `close(self)` hands nothing back.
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
- This crate CALLS `ryo_relations::Terms` (per cell, a held unit service) and `ryo_tree::Locate` (through
  `ScanEnv::Locate`).

### 5r. No method hands out the store

No method of a use case or port takes or returns the worker's store (REVIEW-CHECKLIST.md C2); per-worker state is made
from the injected factory into the worker's scratch. What callers make in the worker's store reaches it this way, build
139's mechanism kept:

| caller | what it makes | how | build 139 |
|---|---|---|---|
| lint, once per job | the request's host tables, text interned beside them (decision 13) | `open` makes them from `ScanInputs.hosted: &[&dyn HostTables]` (one per request, `RequestPlace` indexes it): per host relation one writer of the worker's store prepared from `HostTables::shapes()`, filled by `HostTables::fill(n, &mut dictionary, &mut writer)`, finished and kept in the scratch until `close`; `PlanInputs::hosted` reads them by `EnabledRule.request` | `visit` takes the caller's `host: impl FnMut(usize, &mut Run) -> Result<Tables>` (check_session.rs:880) and calls it in its set-up once per needed binding (`:957`), which runs `bind_tables` (check_session/hosted.rs:56-134) in the worker's run |
| lint, per file | reads the answers | nothing to make: answers are `S::Answers` (M1), read without the store; their words through `ScanScratch::symbols` | `Reported.rows` |
| project, per file | the file's project tables | `file_tables(&self, file, notes, language, wanted, &mut Dictionary, &mut [&mut dyn TableFill])`: `scan` prepares one store writer per wanted relation, lends `fills[n]` for `wanted[n]` with the worker's dictionary, and finishes each into the file's table | `Layout::read_file` then `Layout::slice(&self, run, ..)`, writing into the worker's run (project.rs:159-260) |
| project, per file | the crossing rows | `scan` packs the crossing table (`FileBuffers::pack`) and hands `rows(.., S::Packed, ..)` | `World::carry` packs inside `visit` (mechanisms.md M3) |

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
  `fill` cannot fail); project `ProjectTables` (fills) and `CrossFileSink` (packed rows).
- **A hosted File cell's number is the same in every worker**: it is numbered by its path's place in `run.paths`
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:628` to :633), and every worker's run shares
  that one list (`local.run.paths = Arc::clone(paths)`,
  `@2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:148`,
  and :84), the session's sources in order (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:896`).
- **Tests.** `open_makes_each_request_host_tables_once`; `host_tables_contract` beside the `ProjectTables` and
  `CrossFileSink` cases; `share_binds_nothing` counts `intern` and `bind` calls across `share` (zero).

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| 149 boundary-contract tests through `run_file` | main `execution/tests/boundary_contract/**` (162 files) | **restated**, by group, against `scan`: every one has a tests.tsv row (99 here; section 11). They build main's `PreparedExecutionProgram`, `FileRunInput` and `FactsWorker`, which go; what they assert (rule order, intents, delivery, partiality, refusal order, shared walk, union rows) is behaviour this crate keeps |
| 54 execution use-case tests, 1 scenario | main `execution/src/inbound/use_cases/execution/**` | read one by one. 3 here (the empty request, `capability`, `dispatch`); 48 prove an operator's meaning and go to domain/operators; `edge_columns`, `errored_rule` to inbound/lint; `project_input` to project |
| 13 file-analysis tests | main `core/src/application/file_analysis/service_test*` | split: `visit`, `capture`, `failure`, `recovery`, `resident` restated against `scan`; `gating` to screen, `replay` to cache, `manifest` to project |
| 4 file-pass case tests (19 labelled cases) | main `execution_runtime/.../file_pass/service_test/{counters, demand, lifetimes, roots}` | **restated**: `demand` (a relation no running rule reads is not asked for) and `lifetimes` (rows released after their last reader) are the two properties this crate must keep |
| 22 scan scenarios, 3 tests | 133 `engine/src/inbound/use_cases/scan/{acceptance.feature, use_case_test*}` | **restated** where the behaviour exists: "a relation no enabled program reads is never filled", "a file without a rule's anchor costs that rule no step", "a node whose input is empty in the file is never evaluated", "a table is made on its first read and once, however many programs read it", "a refused or partial relation is a fault, never empty rows" are this crate's contract tests; the operator-meaning ones (as-of, group-max, follow) belong to operators; the three work-allowance scenarios are not carried (no code on main or build 139) |
| 5 provider-fault tests | build 139 `X/check_session/refusal_test.rs` | carried as they are (they test `ProviderFault`, which moves unchanged) |
| 4 fill tests | build 139 `X/reader_run/packet.rs` (`resolving_published_terms_...`, `reset_reclaims_a_local_population_...`, `a_relation_the_provider_does_not_advertise_...`, `a_diagnostic_identity_is_local_...`) | carried, private to the crate |
| 3 answer tests | build 139 `X/finish/answer.rs` 1, `X/finish/session.rs` 2 | carried; `closed_span_after_an_unlocated_node_places_the_finding` is the one test of locating rows while the tree is lent |
| twelve workloads, identical findings | evidence repository `build/ports/short-check.sh` | the gate; not a seam test |
| the seams | none on either side | **new**: `scan_crosses_the_language_once_per_file` (row 24); `a_relation_is_filled_at_most_once_and_only_when_read` (row 12); `scan_binds_nothing_after_open` (binding once at `open`, none per file); `file_answers_are_the_only_output` (no write to project state); `share_binds_nothing` |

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
The scheduler fixture runs one worker on the test's thread. The table fixtures' `CountingAllocator` is the binary's
`#[global_allocator]`.

| Test | What it asserts | Why |
|---|---|---|
| `scan_allocates_nothing_per_cell` | one warm-up `scan` of a file at N = 100,000; then the allocations of `scan` for a file at N = 1,000 equal those for a file at N = 100,000 (`AllocationCount::during`). The findings equal a plain expected table | allocations independent of N: no cell of the file is copied into anything `scan` owns |
| `scan_crossings_equal_the_cells_read` | on the same two files, per file: `owned_cell == 0`; `fact_cell + fact_at == 3 * N` (the select's two predicate columns plus the key column, each cell read once; the gathered output is the store's `gathered_cells`, not a read); `cell == fact_cell`; and `read`, `write`, `prepare`, `distinct`, `column` (the cursors) and `fact_read` are equal at N = 1,000 and N = 100,000 | the table spike C's counters (spike-c.md H10: `owned_cell` 0, `fact_cell` = `cell`): every per-cell crossing is an in-place read of a filled table, and set calls never scale with rows |
| `screen_file_lends_filled_relations` | execute's per-file view as `ScreenFile`: `facts(a)` then `facts(b)` (which fills `b`) leaves `a`'s reader readable. A second `facts(a)` fills nothing. Neither call allocates per cell | earlier readers survive a later fill (the table contract's A5; screen sheet 5n) |

Never in a release build: `CountingStore`, `Crossings` and `CountingAllocator` exist only under `ryo_table`'s `fixtures`
feature, a `[dev-dependencies]` entry (tm-entries.md 6c).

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
| 12 | fill on first use (not measured) | live | The crate's private `PlanInputs::facts(relation, demand)` fills a relation the first time a step or the screen reads it, once per file (`NumberedFacts::fill_columns`, `named.rs:77`; `fills_are_complete`, `:91`); nothing is filled up front. The fill writes through `FileBuffers::write_filled` with the file's `WordMap` into the worker's store (decision 8) |
| 15 | several files through one operator start (slower, +0.894 CPU-s) | lost | Nothing to keep: `scan` is one file; the interface does not batch files |
| 18 | typed packed answers (peak 1,845 -> 1,510 MiB; answer rows 329 -> 58 MB) | live | `RuleAnswer::Rows { rows: S::Answers }`, the store's packed answer rows, made once per rule per file by `Tables::answers` from the located table, as build 139's typed rows (M1); handed up once in `FileAnswers`, no per-row callback (133's `FoundRows::found`). The place is two columns of the located table, built by `gather` and per-column writes with prepared shapes made once per worker (spike F8, D2) |
| 20 | one shared plan per reader, step results reused per file version (64.06 -> 52.95 CPU-s) | live | `open` merges the worker's reader plan once per worker, as build 139's visit set-up (`merged.add`, `:981`; M8); `scan` runs every enabled rule over one `FileBuffers`, so a step shared by two rules is made once per file |
| 38 | empty-run propagation (Django 16.28 -> 14.34) | live | Inside `Run::run` ("stops at the first empty gate"); this crate calls `run` per emitted root, never per step, and its `PlanInputs::facts` answers `Demand::Exists` without filling (build 139's `fill_len`) |
| 41 | known-empty before the step; per-node data flat at plan load (26.49 -> 18.14) | live | The flat per-node data is `PreparedProgram`'s (operators), built once; the known-empty test is in `run`; `scan` adds no per-step crossing |
| 47 | old engine stages 1-9 (228.6 -> 32.6) | lost | Its two ideas live on as rows 7 and 19, both kept (below and the screen sheet) |
| 8 | pack lowered once per request (888 -> 586 M instructions) | live, at risk | `scan` takes rule ordinals into one prepared set, never a plan per rule; nothing in `open` or `scan` lowers |
| 13 | one frozen prepared set for every worker (ten cores fastapi 3.62 -> 1.38 CPU-s; prep 1.637 against 0.351 s) | parked: 89d13a19e | not this crate's item (gate-outcome.md gives it to programs, symbols, screen, operators, lint, scheduler); `open` binds once per worker as build 139 does; the frozen set is a later iteration through `ScanWorkers::share` (levers.md L7). One scratch per worker, not per language: one `FileBuffers`, one dictionary, one set of prepared shapes per worker |
| 7 | file-local rules leave the cross-file phase; inputs released after the last reader (dagster 26.13 -> 22.12; 1,245 -> 477 MiB) | live | `CrossFileSink::rows` is sent only what the plan's cut says crosses; file-local rules answer in `RuleAnswer` and send nothing. Keyed by `CrossingOutput`, so equal crossings of several rules are carried once per file, as build 139's `identify` |
| 22 | columns and indexes once per file version (-5.6 s) | live | `scan` is called once per file version (aliases are lint's mapping); one frame per file serves every rule (`frame.get_or_insert_with`, `:1556`) |
| 24 | one provider call per file (dagster 13.18 -> 12.33) | live | `scan` lends the file once (`reader.visit`, `:1621`); screen, fill and every rule read through that one lend |
| 37 | pools for columns and tables (-14 to -17%) | live | `open` makes the worker's store from the injected `StoreFactory::worker(share)` and `close` ends it on that worker; a table is made and released on one worker; no call hands the store in or out |
| 49 | requirement cache per prepared program and reader | live | lives in screen's prepared `Screens`; `scan` only reads it |
| 50, 51 | file versions shared by inode and content; absence known from the read | live | `ScanFile.read` is the corpus's `FileVersion` or `CorpusError`; `versions` and its `std::fs::read` leave this crate |
| 54 | `PoolBudget::for_workers` | live | the store's constructor (store sheet); `dispatch`'s call at `worker.rs:194` leaves |
| 39 | native reads as columns (django 16.29 -> 13.93 CPU-s) | live | every read in `scan` is static: `ScanEnv::Run: Run<Store>` and the store type fixed by the injected factory (`ScanWorkers::Store`), so a kernel reads cells through `Tables::Reader` and `ColumnRead::at` inlined, never `dyn`; the language interns into the worker's dictionary (`ScanScratch::symbols`), so no symbol cell is translated (decision 9; symbols decision 3) |

**Where each gain's change lands.** Inside this crate alone: row 9 (`887a8531e7`: nothing of the keep switch or parse
cache is in a signature), row 22 (one frame per file version), row 24 (one lend per file, inside `scan`), row 12's
per-file cache (`4b6cf1c93b`: private behind `PlanInputs` and `ScreenFile`, decision 4), the reverted two-step fill
(`1cfebbdfe3`, `d0b8ea76b6`: the order of fill and screen is inside `scan`), and row 7's per-file half (what a file
carries, from the cut). Across crates: row 12 as a whole (operators' `PlanInputs::facts`, screen's `ScreenFile::facts`,
the language's `FactSource::fill`), row 13 (programs, symbols, operators, screen, store, scheduler), row 18
(`a28abaab18`: the packed answer is the store's `AnswerRows`; this crate calls `Tables::answers` once per rule per
file),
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

Where build 139 takes the two counts the event carries, per file, in a product build:

```rust
/// The statement at build 139 check_session.rs:1651: where build 139 takes the counts the gate reads.
clocks.node_runs += exec.stats.total_runs;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1651
/// The statement at build 139 check_session.rs:1652: where build 139 takes the counts the gate reads.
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
  outbound. From `plan` it names only `StepCount`. It imports no `ryoql`, no `project` (project imports this crate:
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
  spike F8, D2), and no symbol cell is translated (symbols decision 3; measured at the gate, row 39).
- nu-hex inside: `src/inbound/use_cases/scan` (the traits and impl), `src/domain` (scanning and the five concepts). The
  crate takes the workspace's lints, not build 139's executor table (PLAN 10.5).

## 10. Decisions for the owner              (each: the example from the code; why; what we get; the outcome)

1. **How a file comes in: `scan` lends it.** Example: build 139's language owns the per-file loop
   (`NumberedReader::visit` calls back once per file, `named.rs:161`) and the tree it lends dies with the callback
   (`check_session.rs:1095`). Why: if `scan` took a lent file, lint would call the language and compute each file's
   demand
   itself, and locating rows, named tables and project-layout tables would happen in lint's callback, outside this
   crate. Outcome: `scan(ScanFile)` with the file's identity and bytes; this crate asks the language once per file (row
   24) through the language's numbered lend and keeps "one file" whole. Accepted (owner: accept all picks for now).
2. **Binding when a worker opens.** Example: every shard of `dispatch` runs `bind` for every binding and merges a new
   shared plan (`check_session.rs:952-990`), interning into its own `Run`. Outcome: `open` binds the worker's programs
   and
   merges its reader plan, once per worker, as build 139's visit set-up does (`check_session.rs:951-991`; mechanisms.md
   M8); programs owns the binding code (`Bind::bind -> BoundPrograms`) and execute calls it at `open`; `scan` binds
   nothing. The frozen set every worker reads (perf row 13, a parked prototype, never measured on build 139) is a later
   perf iteration through `share`. Accepted (owner: accept all picks for now).
3. **Where cross-file data crosses a file.** Example: `visit` writes into `World` itself (`contribute`, `:1563`;
   `insert_empty`, `:1526`; `world.unavailable`, `:1502-1506`) and calls `Layout::slice` (`:1426`). Why: project is
   above
   execute, so execute cannot name project's types, and a file must neither write the cross-file state nor reach into
   it; the population (`collect`, `project.rs:52-120`) must be built by one crate. Outcome: going up, this crate's
   `CrossFileSink<S>` (`rows`, `none`, `notes`, `manifest`) is implemented by project's per-worker hand-over; coming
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
   `report.rs:5-9`), held in the store's `AnswerRows` (`Tables::Answers`, made once per rule per file by
   `Tables::answers` from the located table); `RuleAnswer::Rows { rows: S::Answers }` (mechanisms.md M1). Row 18
   (retained answer rows 329 -> 58 MB) is these rows. Measured at the gate: row 18 on dagster, peak memory and retained
   answer bytes no worse than build 139 (58,324,039 bytes). Answers as store tables is a later perf iteration. Made
   (owner: make it now).

6. **Same-layer imports.** Example: `ScanEnv::PrepareScreens` and `ScreeningPassService<Sc: ScreenUseCase, I>` name
   application/screen, and project's `CrossFileSink` and `ProjectTables` impls name this crate; PLAN section 4 let
   application import domain and outbound only, while `checks/check-graph.py` allows application -> application. Why:
   the screen runs inside the file's lend (decision 1), and the cross-file hand-over must have one type on both sides
   (decision 3). Outcome: same-layer imports are allowed when there is no loop (screen < execute < project), written
   into
   the plan's import rules. Accepted (owner: accept all picks for now).
7. **Main's observer port: not carried.** Example: `ObserverPort { fed, totals, handed, handovers }`
   (`execution_runtime/src/outbound/observer/interface.rs:25` on main, ledger row 85), set by core's lint use case
   (`use_case.rs:170`, `counting`) and read by counting tests; build 139 has no reader of per-step fed rows or per-file
   handover counts (its counters are `Clock`, read through `entry.rs:404-405`). Why: a designed contract is not removed
   on dead-code evidence without asking. Outcome: per-file counts come back by value in `ScanCounters`; the per-step fed
   rows go. `DigestPort` (row 79) is `ryo_cache::KeyWriter`. Accepted (owner: accept all picks for now).
8. **Who holds the worker's store while a file runs.** Example: operators' `run(.., &mut FileBuffers<S>, &mut
   impl PlanInputs, ..)` holds the buffers, which own the store, while the language fills into `&mut dyn
   TableFill`, a writer of that same store, and this crate also writes answer, carried, host and project tables.
   Why: one store per worker (rows 37, 54). Outcome: one memory pool per worker, owned by operators'
   `FileBuffers` and lent back and forth: `run` passes the buffers to the inputs when a relation is asked for
   (`PlanInputs::fill(.., &mut FileBuffers<S>)`), and this crate reaches the store only through the buffers'
   `prepare`, `write`, `read`, `answers`, `pack`, `population`, `release`. Accepted (owner: accept all picks for
   now).
9. **Generic ports against `use-case-ports`.** The scan use case holds its collaborators as type parameters, against
   Tastemaker's `use-case-ports` (a use case holds each collaborator as `Arc<dyn ..Port>`). Outcome: generic ports, per
   PATTERN.md rule 3, one environment `ScanUseCaseImpl<E: ScanEnv>` with the store factory in it. A `dyn` per cell read
   costs about +0.7% on dagster by the table spike (spike.md:112), and perf row 39 (django 16.29 -> 13.93 CPU-s) rests
   on
   static reads; `use-case-ports`' generic form admits it. Settled.
10. **Build 133's `WorkNotice` and work allowance (UNKNOWNS.md U-OWN-05).** Example: build 133 told a rule when its work
   in a file passed a budget; neither main nor build 139 has the code. Why: the memory budget (`MemoryPort`) and the
   per-file counts (decision 7) cover the need. Outcome: not brought back; a later feature, measured on its own when it
   comes. Accepted (owner: sure.).
11. **Three build 133 contracts with no fate (UNKNOWNS.md U-OWN-07).** Example: `FileScanUseCase` (the per-file scan),
   `TextIds` (the SDK's text ids for a provider) and `PlanCodecPort` (a plan's bytes) exist only at f0219b3b3. Outcome:
   `FileScanUseCase` is this crate's `ScanUseCase`, `TextIds` is domain/symbols' intern (`TextId`), `PlanCodecPort` is
   dropped (plans are prepared once per load in memory; the cache keeps findings only, outbound/cache 14.4); each fate
   is a
   row of PLAN.md section 4. Accepted (owner: sure.).
12. **Build 133 scenarios of the restored files (UNKNOWNS.md U11-06).** Example: 16 of build 133's scan scenarios and 8
   of its load scenarios (application/execute moves.tsv:26, domain/programs moves.tsv:14, :43). Why: a behaviour that
   still exists keeps its proof. Outcome: restated: as-of (3), group-max, group-ordinal and follow as domain/operators'
   operator tests; written rows made once, keyed fills (2), the field test, the empty-by-keys join, a key asked twice
   and
   the own tree's embedded elements as this crate's scan scenarios; the rule set, the keyless join, 65 columns and a
   fixed
   name stated twice as domain/programs' load scenarios (17 rows); the allowance (3), statistics (2),
   pack-of-another-engine and cached-pack scenarios stay at f0219b3b3. Accepted (owner: sure.).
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

## 11. Not checked

- **The binding.** Build 139's binding (rule x host tables) is one ordinal only if one load has one set of host
  declarations, which the programs sheet assumes and does not prove. How lint maps an ordinal back to (request, rule,
  slot) is not checked.
- **The 149 boundary-contract tests:** every one of main's 149 boundary-contract tests (61 files under
  `@f4ae3bd802:crates/ryo/crates/execution/tests/boundary_contract/`, `#[test]` counted per file) has one tests.tsv row:
  99 here, 38 application/project, 10 domain/plan, 2 domain/programs, all restated; the 11 of
  `project_phase/{cutting,rewrites,lineage}` were added (plan 10, project 1). checks/tests-coverage.py enumerates only
  build 139's and the restored files, so these were matched by a per-file count. The 54 use-case tests were read one by
  one and placed by what they prove. Build 133's 22 scan scenarios: 6 restated here, 16 stay at f0219b3b3
  (tests-coverage.tsv "not restored").
- **The middle of `visit`** (`:1130-1374`: provider facts and words, the content screen with `populate`, the lazy fills,
  partial coverage, named tables, operator columns) was read in outline. The work orders give every line of the range
  one owner (checks/coverage.py): `check_session.rs` 1009-1178 and 1184-1645 go to this crate's `scan/use_case.rs`, only
  1179-1183 (the `Demand` handed to `populate`) to the screen's `types.rs`; inside the range the screen is reached by
  calls only (`contents.excludes` at `@2a207464c:crates/ryo/crates/executor/src/check_session.rs:1175`, `screen.exclude`
  at :1286), with the fill between them at :1223 (`packet.fill_numbered`), the order mechanisms.md M15 keeps.
- **`open` per worker for all languages.** Build 139 dispatches per language (`dispatch` and its shards run once per
  reader) with a fresh `Run` and pool share per shard; this crate opens one scratch per worker over every language.
  Whether one worker scanning files of mixed languages costs more than build 139's per-language rounds (a larger
  `FileBuffers` touched, several readers open) is not measured.
- **Line and column location** needs the bytes and an offset only (`coordinates.rs:16`), so it is domain/tree's
  `ryo_tree::Locate` (concept `locate/`), the one home execute and project both call (project decision 8).
- **The executor's `Clock` timings** (`prepare`, `read_parse`, `screen`, `evaluate`, ...) are not on the contract: only
  `node_runs` and `nodes_made` are read outside the executor (`entry.rs:404-405` and the two benchmark files); no reader
  of the executor's `Clock` exists outside `crates/executor` at 2a207464c (`git grep -w Clock`: the command line's
  `cli/src/timings.rs:178` and the harness's `benchmark/src/application/measurement/phases.rs:11` are their own structs
  of that name). No engine crate reads a clock: the `ScanClocks` keys come only from the injected run-counters adapter
  (`InstrumentsRunCountersAdapter`), zero under `InstrumentsOff`; build 139's `bench-hooks` feature no longer exists.
- **Tastemaker:** build 139's stale `crates/ryo/tastemaker.toml` line 71 is reported, not fixed.
- **Lines naming a ryo_table type** depend on the table contract (domain/table/spike.md).

## Other crates

- `ScanEnv` holds `PrepareScreens` (M14) and `Locate`; no `LocateService` is named in this crate.
- `open`, per worker: `Dictionary::seeded(programs.symbols())` (M12), `Bind::bind` once per language of `ScanInputs` and
  once for unclaimed files, each `BoundPrograms` kept in the scratch, then `prepare_screens` per language and for the
  unclaimed files.
- Host tables: lint's private `RequestHosts` implements `HostTables`; lint decodes answers through
  `ScanScratch::symbols`.
- The screen's `fixtures` feature is a dev-dependency here, to run screen's ScreenFile contract cases. tests.tsv carries
  `one_path_seen_under_two_corpus_values_with_one_disk_identity_is_read_once` (this crate keeps build 139's `versions`
  grouping). M33's helper is `SpreadUseCase::spread` (scheduler). `ReaderPlan`'s code is programs' (`bind/service.rs`)
  and plan's (`logical`).
- moves.tsv rows 47 and 100-103 (answer.rs into the store's `answer_rows/value.rs`) cite outbound/store, which claims
  them; the per-file word translation's owner is the store (store decision 8); every test-group destination follows the
  one rule `<x>_test/<group>/test.rs` (127 rows).

## Profiling

Takes the kit: `ScanUseCaseImpl::new` (`E::Instruments`), `ScreeningPassService::new`. Points: one `ExecutePoint` enum
on the listing (private) with `From<ExecutePoint> for PointName`:

- `execute.open` (`Open`)
- `execute.open.host_tables` (`OpenHostTables`)
- `execute.open.seeded` (`OpenSeeded`)
- `execute.open.tree` (`OpenTree`)
- `execute.share` (`Share`)
- `execute.share.freeze` (`ShareFreeze`)
- `execute.share.declared_terms` (`ShareDeclaredTerms`)
- `execute.scan` (`Scan`)
- `execute.scan.demand` (`ScanDemand`)
- `execute.scan.read_parse` (`ScanReadParse`)
- `execute.scan.contents` (`ScanContents`)
- `execute.scan.fill` (`ScanFill`)
- `execute.scan.checks` (`ScanChecks`)
- `execute.scan.publish` (`ScanPublish`)
- `execute.scan.named` (`ScanNamed`)
- `execute.scan.project_tables` (`ScanProjectTables`)
- `execute.scan.clear` (`ScanClear`)
- `execute.scan.next_file` (`ScanNextFile`)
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

Swappable parts injected through `new`: the screening pass: contents screen, fill, checks screen, publish of `Answered`
(M15).

Landing-gate lines (per-step points):

- `execute.scan` and its eight `execute.scan.*` points (per file): +0.2% instructions or less against build 139 on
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
enters `execute.scan.contents`, `.fill`, `.checks`, `.publish`. The last six points (`.open.seeded`, `.open.tree`,
`.share.freeze`, `.share.declared_terms`, `.scan.clear`, `.scan.next_file`) are the once-per-worker, per-file and
per-call
calls of symbols, tree and relations their specs assign to the caller. The `ScreeningPass` and `ScreenedFile` lines sit
under PORTS.
