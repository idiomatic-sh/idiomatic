# outbound/corpus
STATUS: drafted (28 Nov 2026; reviewed in review.md, not agreed). Bead ryo-fmx3.1.13.23.4.16. No line names a `ryo_table` type, so nothing here waits on the table spike.
Revised after review.md (28 Nov): `GlobSchemaError` is defined here (absorbing the first draft's `GlobError`) with `Glob` made opaque behind `TryFrom<&str>` (B1), and decision 1 now follows the B10 recommendation (corpus imports language).
Adversarial review (28 Nov): a listed inventory no longer stats every file (that undid row 51 on the one-worker Tastemaker cell), the listing moved to `inventory` so one corpus value per root and given files serves a whole call (the tip's memo and read sharing), both factories return one `CorpusAdapter`, `observe_entry` allocates nothing per lookup, and `Missing` keeps the host's text. Findings and the needs on other sheets: `adversarial-review.md`. Lines it changed are marked [ADV].
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.155; REVIEW-CHECKLIST.md A1..L4, findings and fixes in review.md): the contract cases sit beside the use case (A2), `ExecutablePermission` and `FileBytes` list under USE CASES (A2), section 1 no longer claims the path globs (H1), the Files list matches the listing (D2, D4: the ignore adapter split under 400 lines), rows 4 and 10 join section 7 (F1), the disk-call rows move to the ignore adapter's tests (I3), the stat gate runs on the linter images against build 139 (F4). Lines changed carry `[changed: REVIEW 29 Nov: ..]`.
System review (28 Nov): the cache sheet now agrees with decision 3 (corpus hands `Stamp`, the cache hashes), lint reads every file inside its job and keeps no bytes across steps (item 1), and `Box<P>` forwards `PathGlobsUseCase` for the SDK.

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces, `@rev:path:line`.
`C` below is `crates/ryo/crates/core/src/outbound/corpus`; `X` is `crates/ryo/crates/executor/src`.

## 1. Owns
The files a request covers, as the disk or the caller has them.

One thing. Listing them, reading one and telling whether a path is there are three questions about that one set, asked
of one authority, which is why main put them behind one port. The "and" test passes. [changed: REVIEW 29 Nov: H1: was
"and choosing which of them a rule's globs name ... The path globs belong here because they choose files (PLAN 8.2, agent
F)": the path globs moved to inbound/lint (DATAFLOW 29 Nov, section 5df), so choosing files is lint's; the text globs a
rule's `where` compares (`glob_any`) stay with domain/operators]

## 2. On main (f4ae3bd802)
**Where.** Three homes, 1,036 Rust lines without tests or fixtures, 2,405 with them:
- `core/src/outbound/corpus` (+ `corpus.rs`): 735 lines, the port, two adapters (`ignore` 371 + 19 + 28 lines; `memory`
  170 + 4), errors, types, factory; fixtures `contract.rs` 141, `fake.rs` 124.
- `execution/src/outbound/matching` (+ `matching.rs`): 117 lines, `MatchingPort` and a globset adapter over `ryo_matching`.
- `values/src/domain/files` (+ `files.rs`): 184 lines, the data types the port names.
- plus 3 of the 11 methods of `ryo_matching`'s `MatchingUseCase` (the path globs), and the five file words it borrows from
  `ryo_language` (`FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState`, `GivenProjectInventory`).

**The contract, word for word.**
```
pub trait CorpusPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:10
fn inventory(&self) -> Result<CorpusInventory, CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:17
fn read(&self, entry: &CorpusEntry, into: &mut FileBytes) -> Result<(), CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:25
fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:33
fn observe_entry(&self, path: &FilePath) -> EntryObservation;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:36
pub trait MatchingPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:8
fn compile(&self, globs: &[Glob]) -> Result<GlobsMatcher, MatchingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:14
fn parse(&self, glob: &Glob) -> Result<(), MatchingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:21
fn compile_globs(&self, globs: &[GlobPattern<'_>]) -> Result<CompiledGlobs, MatchingError>;  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:49
fn parse_glob(&self, glob: GlobPattern<'_>) -> Result<(), MatchingError>;  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:55
fn match_globs(&self, globs: &CompiledGlobs, path: &std::path::Path, hits: &mut GlobHits);  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:57
```
Types it names: `pub struct CorpusInventory(pub Vec<CorpusInput>);` (corpus/types.rs:7), `pub enum PathStat {` (corpus/types.rs:16), `pub enum CorpusError {` (corpus/errors.rs:5) (`Unreadable`, `Unstable`, `TooLarge`), and in values:
```
pub enum ExecutablePermission {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:10
pub struct CorpusEntry {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:24
pub enum CorpusInput {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:38
pub struct CorpusFile {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:64
pub enum CorpusListing {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:75
pub struct FileBytes(pub Vec<u8>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:84
pub struct GlobsMatcher {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:121
pub matches: Arc<dyn Matching>,  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:123
```
**Public items: 38.** core's corpus 11 (`CorpusPort`, `CorpusInventory`, `SkippedDirectories`, `PathStat`, `CorpusError`,
`factory::{ignore, memory}`, `fixtures::contract::{Scenario, CASES, check}`, `fixtures::fake::CorpusFake`); execution's
matching 6 (`MatchingPort`, `factory::globset`, `fixtures::contract::{CASES, answer, check}`, `fixtures::fake::MatchingFake`);
values' files 21 (counted by `^\s*pub (trait|struct|enum|fn|type|const) ` over the three directories).

**Implementors.** `CorpusIgnoreAdapter` (the disk; a parallel `ignore` walk, `builder.build_parallel().run(|| {` (ignore/adapter.rs:106); a listing stats each named path
in parallel, `fn listed(` (ignore/adapter.rs:159); a read
is stable or read once more, `for _ in 0_i32..2_i32 {` (ignore/adapter.rs:280), with an `fstat` before and after
it), `CorpusMemoryAdapter` (files given as text, and the host's `GivenProjectInventory`), `CorpusFake`. `MatchingPort`:
`MatchingGlobsetAdapter`, `MatchingFake`.

**Callers (files per crate, by `git grep -l "CorpusPort|corpus::factory|outbound::corpus"`, tests included).** core 43
(the lint use case `corpus: Arc<dyn CorpusPort>`; `FileAnalysis` reads every file through it,
`if let Err(error) = self.corpus.read(file, &mut worker.tables.bytes) {` (file_analysis/service.rs:204); storing lists it
`.map(|inventory| inventory.0)` (storing/service.rs:125); project
context stats consulted paths `.any(|path| !matches!(corpus.stat(path), Ok(PathStat::Missing)))` (project_context/service.rs:132); cross-file is built over it
`pub fn new(corpus: Arc<dyn CorpusPort>, publication: Arc<dyn PublicationUseCase>) -> Self {` (cross_file/service.rs:62)); sdk 3 (the composition builds
`Arc::new(corpus::factory::ignore(root, listing, beside, skipped))` (lint/composition.rs:143) or
`Arc::new(corpus::factory::memory(files, inventory))` (lint/composition.rs:146)); cli 7. `MatchingPort`: core's lint
compiles each rule's placement globs once per request, `matching: &dyn MatchingPort,` (lint/service.rs:82), `.compile(&placement.globs)` (lint/service.rs:90); the SDK parses each glob of a request.

**Proof.** 9 `#[test]`: ignore adapter 2 (`succeeds`, `refuses`) over 17 case rows, memory adapter 2 over 11 rows, the fake
2, the globset adapter 2, the matching fake 1. The port contract, 5 rows every adapter runs
(`pub fn check(adapter: &impl CorpusPort) {` (fixtures/contract.rs:81)):
`every_file_listed_reads_back_with_the_size_listed`, `every_file_listed_stats_as_it_is_listed`,
`a_path_where_no_file_is_stats_as_none`, `every_file_listed_is_observed_as_a_file`, `a_file_that_is_not_listed_is_refused`.
The globs contract, 3 rows (`a_star_crosses_no_slash_and_two_stars_cross_any`, `a_path_that_matches_nothing_has_no_hits`,
`a_glob_that_is_not_one_is_refused`). `ryo_matching` adds 5 tests and 2 scenario outlines, shared with the regex and text
globs. One divan bench (section 8).

**Tastemaker entries.** None names the concept (`git grep -i corpus` over `crates/ryo/tastemaker.toml` and
`crates/ryo/tastemaker/` finds only the allocation test's description and two changelogs).

Quoted in this section, one per line:
```
pub struct CorpusInventory(pub Vec<CorpusInput>);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/types.rs:7
pub enum PathStat {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/types.rs:16
pub enum CorpusError {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/errors.rs:5
builder.build_parallel().run(|| {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:106
fn listed(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:159
for _ in 0_i32..2_i32 {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:280
if let Err(error) = self.corpus.read(file, &mut worker.tables.bytes) {  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:204
.map(|inventory| inventory.0)  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:125
.any(|path| !matches!(corpus.stat(path), Ok(PathStat::Missing)))  @f4ae3bd802:crates/ryo/crates/core/src/application/project_context/service.rs:132
pub fn new(corpus: Arc<dyn CorpusPort>, publication: Arc<dyn PublicationUseCase>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/service.rs:62
Arc::new(corpus::factory::ignore(root, listing, beside, skipped))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:143
Arc::new(corpus::factory::memory(files, inventory))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:146
matching: &dyn MatchingPort,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/service.rs:82
.compile(&placement.globs)  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/service.rs:90
pub fn check(adapter: &impl CorpusPort) {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/fixtures/contract.rs:81
```

## 3. On the perf branch (2a207464c)
**Where.** The designed homes are still there and shrank: core's corpus 551 lines without tests (541 + 10; the memory
adapter, its factory function, the fake and their 361 test lines deleted; an orphan 7-line `adapters/memory.rs` is left that
nothing declares, `pub(crate) mod adapter;` (adapters/memory.rs:3)),
execution's matching 117 (the fake deleted), values' files 184 (unchanged: `git diff --stat` empty). The port's text is
unchanged (`git diff` of `interface.rs`, `types.rs`, `errors.rs`: empty):
```
fn read(&self, entry: &CorpusEntry, into: &mut FileBytes) -> Result<(), CorpusError>;  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/interface.rs:25
pub fn ignore(  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/factory.rs:9
```
**Public items: 35** in those homes (9 + 5 + 21), plus about 14 public items of the concept in the executor (below).

**Who calls the port: one file.** The SDK walks a `Corpus::Walked` request and hands the executor a list:
```
let walk = ryo_core::outbound::corpus::factory::ignore(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:38
let inventory = walk.inventory().map_err(|error| LintError::Io { what: Port::Corpus, reason: error.to_string() })?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:44
```
`read`, `stat` and `observe_entry` have no caller outside the adapter's own tests. The cli names only
`SkippedDirectories` (4 files). `MatchingPort::compile` has no product caller; only `parse` is called,
`match super::composition::build_matching().parse(&CoreGlob(text.into())) {` (lint/schemas.rs:45).

**What the run actually calls: the executor's own disk reads, in six places.**
- Reading: `pub fn versions<'s>(` (src/check_session.rs:726), one call per group of
  sources that share a relative path across roots: alone,
  `let bytes: Arc<[u8]> = std::fs::read(path)?.into();` (src/check_session.rs:744);
  in a group, stat, key by identity, read once:
  ```
  let meta = std::fs::metadata(&path)?;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:782
  let inode = (meta.dev(), meta.ino(), src.environment.as_ref().map(|e| &e.id));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:783
  Arc::from(std::fs::read(path)?),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:789
  let key = (data.len(), src.provided.as_ref().map(|_| src.permission), perm, src.environment.as_ref().map(|e| &e.id), Arc::clone(&data));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:799
  ```
  Files given as text skip the disk: `pub provided: Option<Arc<[u8]>>,` (src/check_session.rs:189). Its answers: `pub struct Version<'s> {` (src/check_session.rs:707), `pub struct ReadFailed {` (src/check_session.rs:718) (`reason`, `missing`).
- Absence: each source remembers what its read found, `pub seen: std::sync::atomic::AtomicU8,` (src/check_session.rs:191), `fn saw(&self, read: &std::io::Result<()>) {` (src/check_session.rs:217), and `pub fn is_absent(&self) -> bool {` (src/check_session.rs:200) asks the disk only of a file no read reached,
  `let absent = std::fs::metadata(Path::new(&*self.root).join(&self.path))` (src/check_session.rs:209); its one caller,
  `Some(&id) => schedule.sources[id].is_absent(),` (replay/closed_workers.rs:32), still stats paths no source holds,
  `None => std::fs::metadata(std::path::Path::new(&**root).join(path))` (replay/closed_workers.rs:33).
- Sizes for shard weights, one stat per file:
  `std::fs::metadata(Path::new(src.root.as_ref()).join(&src.path))` (check_session/worker.rs:117).
- A refusal's text, by opening the file again:
  `std::fs::File::open(std::path::Path::new(&*self.schedule.sources[slot].root).join(&self.schedule.sources[slot].path))` (replay/batch.rs:740).
- The executable bit, one stat per file for `filesystem.executable`:
  `Ok(std::fs::metadata(path)?.permissions().mode() & 0o111 != 0)` (src/host_columns.rs:15).
- The project's entries: `pub enum Authority {` (check_session/project.rs:284)
  (`Given`, `Disk`, `Scoped`), `pub fn observe(&self, files: &[l::FilePath], path: l::FilePath) -> EntryObservation {` (check_session/project.rs:313), which on disk is
  `Some(root) => match std::fs::metadata(Path::new(root).join(&*path)) {` (check_session/project.rs:327) (main's `observe_entry` again, line for line);
  memoised per admission epoch in `pub struct Environment {` (check_session/project.rs:583) by
  `pub fn physical(&self, path: &Path) -> l::ObservedEntryState {` (check_session/project.rs:615), listed for the store by
  `pub fn observed(&self, mut read: impl FnMut(&Path, l::ObservedEntryState)) {` (check_session/project.rs:603), and lent to languages through
  `impl l::FileProject for Environment {` (check_session/project.rs:629).

And a seventh, in the kept store (outbound/cache's sheet): `pub struct Stamp {` (stored/request_answers.rs:29), built by
`pub fn from_metadata(m: &fs::Metadata) -> Self {` (stored/request_answers.rs:38), and
`pub fn observe(&mut self, p: &Path, mode: Probe) -> Option<Key> {` (stored/request_answers.rs:202), which stats
(`fs::metadata(p).ok()?` (stored/request_answers.rs:220)),
opens and reads (`let f = fs::File::open(p).ok()?;` (stored/request_answers.rs:222)) and hashes
(`let digest = *blake3::hash(&self.buffer).as_bytes();` (stored/request_answers.rs:265)) on its own.

**Path globs: a second implementation in the SDK**, with its own `globset` dependency (added to `sdk/Cargo.toml` on the tip):
```
pub(super) enum PathFilter {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:13
pub(super) fn compile(names: &[sdk::Glob]) -> Result<Self, String> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:19
fn prefix_ranges(&self, inventory: &[String]) -> Option<Vec<std::ops::Range<usize>>> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:55
pub(super) fn files(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:161
.filter(|p| inventory.binary_search_by(|v| v.as_str().cmp(p)).is_ok())  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:185
let matcher = PathFilter::compile(names)?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:306
```
Literal include lists probe the sorted listing; patterns with a fixed prefix search ranges of it; anything else scans.

**Proof.** 4 `#[test]` in the designed homes (ignore adapter 2 over the same 17 rows; globset adapter 2), the port contract's
5 rows (now run by one adapter), the globs contract's 3 rows, and `walk_test.rs` 1 (the store-directory skip). Nothing tests
`versions`, `is_absent`, `Authority::observe` or `PathFilter` as a contract; `project_test.rs` exists beside `project.rs`
(not read). FACT 29 Nov: read: 2 tests over `Authority::Given`, carried by application/project (section 11).

Quoted in this section, one per line:
```
pub(crate) mod adapter;  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/memory.rs:3
match super::composition::build_matching().parse(&CoreGlob(text.into())) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:45
pub fn versions<'s>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:726
let bytes: Arc<[u8]> = std::fs::read(path)?.into();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:744
pub provided: Option<Arc<[u8]>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:189
pub struct Version<'s> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:707
pub struct ReadFailed {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:718
pub seen: std::sync::atomic::AtomicU8,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:191
fn saw(&self, read: &std::io::Result<()>) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:217
pub fn is_absent(&self) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:200
let absent = std::fs::metadata(Path::new(&*self.root).join(&self.path))  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:209
Some(&id) => schedule.sources[id].is_absent(),  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:32
None => std::fs::metadata(std::path::Path::new(&**root).join(path))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:33
std::fs::metadata(Path::new(src.root.as_ref()).join(&src.path))  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:117
std::fs::File::open(std::path::Path::new(&*self.schedule.sources[slot].root).join(&self.schedule.sources[slot].path))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:740
Ok(std::fs::metadata(path)?.permissions().mode() & 0o111 != 0)  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:15
pub enum Authority {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:284
pub fn observe(&self, files: &[l::FilePath], path: l::FilePath) -> EntryObservation {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:313
Some(root) => match std::fs::metadata(Path::new(root).join(&*path)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:327
pub struct Environment {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:583
pub fn physical(&self, path: &Path) -> l::ObservedEntryState {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:615
pub fn observed(&self, mut read: impl FnMut(&Path, l::ObservedEntryState)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:603
impl l::FileProject for Environment {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:629
pub struct Stamp {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:29
pub fn from_metadata(m: &fs::Metadata) -> Self {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:38
pub fn observe(&mut self, p: &Path, mode: Probe) -> Option<Key> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:202
fs::metadata(p).ok()?  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:220
let f = fs::File::open(p).ok()?;  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:222
let digest = *blake3::hash(&self.buffer).as_bytes();  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:265
```

## 4. What changed between them
- **Removed:** the memory adapter, its factory function, the corpus fake, their tests (`f2d1845a4f`: "the lint store port
  is deleted ... and the memory corpus adapter with it"); the matching fake and the corpus fake's fixtures (`35b6eaf0cf`:
  "delete what audit B lists (modules nothing calls ...)"). The memory adapter is a designed contract dropped because
  nothing called it, the case the owner forbade on 27 Nov; the bench lost its second variant with it,
  `Self::Memory => Box::new(memory(files.to_vec(), GivenProjectInventory::default())),` (corpus/bench.rs:44).
- **Bypassed, not changed:** the port is intact but the run reads, stats and observes the disk from the executor (section
  3). The inode and content sharing came with `ec0f8b6c7d` ("Share bound programs, file versions and rule-file answers
  across a check", 23 Nov, not on main); the absence-from-the-read with `eb28df5638` (27 Nov, build 136). The path-glob
  selection moved into the SDK with the session glue (`ce8077f9af`, `5094c6add3`); its literal probe and prefix ranges were
  measured on 24 Nov (section 7).
- **Added:** nothing to the port. The executor's reads use `Arc<[u8]>` where the port fills a caller buffer.
- **Lost that should not have been:** the memory adapter and its 11 case rows, the corpus fake and its "a file that changes
  while it is read is refused as unstable" test, the matching fake; the read-stability check (main reads twice and refuses
  an unstable file; the tip's `std::fs::read` takes whatever it gets); one place that reads the disk (the tip reads it in
  seven).

Quoted in this section, one per line:
```
Self::Memory => Box::new(memory(files.to_vec(), GivenProjectInventory::default())),  @f4ae3bd802:crates/ryo/crates/core/benches/performance/corpus/bench.rs:44
```

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)
[changed: REVIEW 29 Nov: A7: today api.txt has **52 public lines** (47 USE CASES, 0 PORTS, 5 FACTORIES), the path globs gone to lint (5df); the counts below are the record before DATAFLOW 29 Nov] [ADV, owner 28 Nov] `api.txt` beside this sheet: **44 public items** (2 traits, 8 methods, 22 types, 5 impls, 3 factories, 4 fixtures;
19 enum variants on their own lines), against 38 on main and 35 + about 14 on the tip. Of its 63 lines: 24 `[main]`,
24 `[changed]`, 11 `[new]`, 4 `[perf]` (42 items and 57 lines before the owner's no-Option pass, section 5f, which added
`StampedEntry` and `FileOrigin`; 52 lines and 36 items before the adversarial review: it added `CorpusAdapter` and its impl,
three `impl` lines of `Glob` and `GlobSchemaError`, and `PathGlobsFake`, and withdrew `CorpusInput::Missing`).

### 5a. The claim it starts from, checked
Appendix A 3.14 drafts `CorpusPort { inventory, read -> FileVersion, stat, observe_entry }`,
`FileVersion { bytes: Arc<[u8]>, stamp: Stamp, content: Key }` and `GlobsUseCase { compile, parse }`. Checked against the code:
- The four port methods are main's verbatim (`interface.rs:17, 25, 33, 36`), unchanged on the tip. Kept, `read` changed.
- `content: Key` is **not** carried. `Key` is the kept store's (`stored::Key`, a blake3 digest), and hashing every read is the
  cost perf row 10 measured as unjustified (+600 M instructions). The tip keys a version by identity and bytes, not by a
  hash (`check_session.rs:783`, `:799`). Decision 3.
- `GlobsUseCase { compile, parse }` is not enough for its one real caller: the tip's selection is `CallCache::files` over a
  sorted listing, and its speed is the listing search, not the compile. `select` is added; the trait is named
  `PathGlobsUseCase` so it is not read as the text globs operators owns (`Function::GlobAny`). Decision 2.
- Appendix A puts the executor's `versions` and the store's stamps behind the port. Checked: the disk part goes behind it;
  the slot grouping inside `versions` (`aliases`, `FilePrograms::admit`, the `environment.id` in the key) is execute's,
  because it is about which answers a version serves, not about files.

### 5b. The port
```
pub trait CorpusPort: Send + Sync {                                        @main
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;  // [ADV] CHANGED: the listing is the argument
    fn read(&self, entry: &CorpusEntry) -> Result<FileVersion, CorpusError>;   // CHANGED
    fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError>;      // main
    fn observe_entry(&self, path: SourcePath<'_>) -> ObservedEntryState;   // [ADV] CHANGED: borrowed in, Copy out; memoised per value
    fn observed(&self, into: &mut Vec<EntryObservation>);                  // tip's Environment::observed
}
```
- `read` returns `FileVersion { bytes: Arc<[u8]>, stamp: Stamp }` (`@new`). Main filled a caller buffer
  (`interface.rs:25`), which forces a copy into an owned buffer whenever bytes outlive the visit; the tip's whole run holds
  `Arc<[u8]>` (`check_session.rs:744`, `:789`) and keeps it past the visit for a pending closed reader. Given files are
  `CorpusFile { bytes: Arc<[u8]> }` and are handed out by `Arc::clone`, as `Source::provided` is today. [ADV] The stamp is
  the read's one `fstat` on the open file (which `std::fs::read` already makes on the tip), so the store can keep it
  without a second stat; for a listed file it is the only stamp there is.
- [ADV] `inventory` takes the listing (main fixed it in the factory). A walked entry carries the walk's `Stamp` (identity,
  size, write and change times, executable bit), which the walk already pays for (`entry.metadata()`). A listed entry is
  `CorpusEntry::Listed(path)` (5f), the caller's paths moved in with no copy and **no syscall**: the tip's run never stats
  a listed file before reading it (the SDK passes a listed corpus through untouched, `walk.rs:28`; a lone file is read with
  no stat, `check_session.rs:744`; the shard-weight stat only runs with more than one worker, `worker.rs:81`, `:117`), and
  main's `fn listed(` (one parallel stat per named file) would add one stat per listed file per request on the one-worker
  Tastemaker cell, undoing row 51. Absence comes from the read: `CorpusError::Missing { path, reason }` (`@new`), told
  apart from `Unreadable`, where main folded "not found" into `Unreadable`; `reason` is the host's text, which the tip keeps
  (`ReadFailed { reason, missing }`) and prints in a refusal (`batch.rs:740`). So: `is_absent` (`:209`),
  `closed_workers.rs:33`, the executable stat (`host_columns.rs:15`, now `FileVersion.stamp.executable`) and the refusal's
  reopen (`batch.rs:740`) are answered by the read; the inode stat (`check_session.rs:782`) is a `stat` the caller makes only
  to group one path seen under two corpus values, and the shard-weight stat (`worker.rs:117`) a `stat` only when sharding,
  both as on the tip.
- `stat` is main's but for its found answer: `PathStat::Found(StampedEntry)` always carries a stamp (5f), so the kept store's validity check
  (`request_answers.rs:220`) asks the corpus instead of the disk.
- [ADV] **One corpus value per root and given files, per call.** On the tip, every request of a call with the same authority
  and overlay shares one root id and one `Environment` (`entry.rs:439`), its listed paths are added to that root (`:471`),
  and the disk memo is one `Mutex` per environment (`project.rs:591`), cleared once per call (`entry.rs:375`). With the
  listing an argument, the corpus value is that root id: lint makes one per distinct (root, given files) per call and asks
  each request's `inventory(listing)` of it; its memo lives one call, which replaces the epoch counter. Made per request,
  as lint's factory first said, the memo would be per request and a file version shared by several requests (row 50) would
  have no single observing authority (decision 6).
- `observe_entry` [ADV] takes a `SourcePath<'_>` and returns the `ObservedEntryState`: the language's
  `FileProject::entry(&self, &Path) -> ObservedEntryState` calls it per lookup, and main's `&FilePath -> EntryObservation`
  made the bridge allocate a `FilePath(Box<str>)` and drop a cloned one on every memo hit, where the tip's hit allocates
  nothing (`BTreeMap<PathBuf, _>::get`, `project.rs:622`). It answers a given path `File` and a prefix of one `Directory`
  (the tip's `Environment::entry`, `project.rs:642`; main's ignore adapter answered only an exact given path), then one disk
  lookup per path for the life of the value, in a `Mutex`ed map the workers share (the tip's `Environment::physical`).
  `observed` lists the disk lookups, for the kept store's proof (the tip's `Environment::observed`, `project.rs:603`). The
  `Given` authority is the memory adapter (`GivenProjectInventory`'s completeness claim decides `Missing` against
  `Unknown`; its default, `Partial`, answers as the tip's `Authority::Given`), `Disk` is the ignore adapter. `Scoped {
  roots }` is not the corpus's: the roots are a language request's search scope (`ryo_language::ProjectSearchScope`).
- [ADV] `factory::ignore` and `factory::memory` return one opaque `CorpusAdapter` (either adapter inside), because lint holds one
  corpus type `Co` (lint api.txt:39) and a `Given` request needs the memory adapter while a disk request needs the ignore
  adapter; two `impl CorpusPort` types cannot come out of one closure (main hid this behind `Arc<dyn CorpusPort>`,
  sdk `composition.rs:141`). One match per call, per file at most.
- The `impl FileProject for Environment` cannot move here: `FileProject` is outbound/language's trait and language must not
  depend on corpus. The bridge, about 20 lines over `CorpusPort::observe_entry` and the request's supplied paths, goes to
  application/execute, which imports both. The project sheet's decision 4 says "Environment and Authority to
  outbound/corpus"; this sheet takes their disk part and their memo, and hands the bridge to execute (decision 1).
  OWNER 28 Nov no Option (reconcile, for project's `ProjectInputs.observe` and execute's `ScanFile.observe`, both now
  always given): every request has a corpus value (lint makes one per root and given files, with `disk_corpus` or
  `given_corpus`), so the bridge over it is the request's `FileProject` in every case. The tip's fallback when no
  `Environment` was built, the bare `Authority` (`project.rs:54-57`), is that same value: `Given` the memory adapter,
  `Disk` the ignore adapter; no second, memo-less `FileProject` is offered, and none is `Option`.

### 5c. Path globs
```
pub trait PathGlobsUseCase: Send + Sync {                                  // changed: MatchingPort + 3 matching methods
    fn compile(&self, globs: &[Glob]) -> Result<PathGlobs, GlobSchemaError>;
    fn parse(&self, glob: &Glob) -> Result<(), GlobSchemaError>;
    fn select(&self, listing: &[FilePath], all_of: &[&PathGlobs], none_of: &PathGlobs, into: &mut Vec<ListedNumber>);
}
```
- `PathGlobs` is opaque and concrete: the tip's `PathFilter { Literals, Patterns { set, prefixes } }` (`call_cache.rs:13`).
  Main's `GlobsMatcher { matches: Arc<dyn Matching> }` (`types.rs:121`, `:123`) made every path a `dyn` call; it goes.
- `select` is `CallCache::files` (`call_cache.rs:161`) without its memo: `listing` is sorted and unique (the caller
  interns it, as `CallCache::inventory` does), `all_of` are the request's and the rule's include sets, `none_of` the rule's
  exclude set; it writes the places of the chosen files as `ListedNumber(u32)` (`@new`), so no path is copied. Literal sets
  probe the listing by binary search (`call_cache.rs:185`); prefixed patterns search ranges of it when that costs fewer
  comparisons than a scan (`call_cache.rs:55`); otherwise it scans. The memo of selections (`selections`, keyed by the four
  interned ids) stays with the caller, inbound/lint, which owns the call cache. [ADV] An empty `all_of` set admits every
  path and an empty `none_of` set none, as the tip's `matches(path, empty_matches)` (`call_cache.rs:77`).
- [ADV] `Glob` keeps the tip's `AsRef<str>` and `Display` (`types.rs:39`, `:45`) and `GlobSchemaError` its message
  (`schemas.rs:21`): the compile, lint's keys and Tastemaker's messages read them.
- `GlobSchemaError { glob, reason }` is main's `MatchingError::BadGlob`; `InvalidRegex` cannot come from a path glob.
  **Revised after review.md (B1).** The SDK re-exports `ryo::linter::GlobSchemaError` from this crate (sdk api.txt:87)
  and no listing defined it. It is the tip SDK's public error of `Glob::try_from`:
  ```
  pub struct GlobSchemaError {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:22
  impl TryFrom<&str> for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:40
  pub struct Glob(pub(super) Box<str>);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:37
  ```
  Its `{ glob, reason }` is the first draft's `GlobError`, both being `MatchingError::BadGlob`, so they are one type:
  `GlobSchemaError` (the name users already have) is the error of `Glob::try_from` and of `PathGlobsUseCase::{compile,
  parse}`, with `Box<str>` fields. `Glob` takes the SDK's shape, its field private, so the only way to make one is
  `TryFrom<&str>`, which refuses a bad glob where it is made (the sdk sheet's decision 5 and its two carried refusal
  tests). `ExecutablePermission`, which review B1 also lists under corpus, was already defined here (`[main]`); the SDK
  names it through lint (section 11).
- `globset` becomes this crate's dependency and leaves the SDK; `ryo_matching` loses its three path methods (the operators
  sheet takes the other eight). One implementation remains.

### 5d. How it is built
[ADV] `factory::ignore(root, beside, skipped)` is main's (`factory.rs:9`) without the listing; `factory::memory(files,
inventory)` is main's, restored (`factory.rs:20`), with its files indexed by path (main scanned the list on every `read` and
`stat`); both return `CorpusAdapter`, and a given file's stamp is made once, when the value is made (main hashed the bytes on
every `inventory` and `stat`). `factory::globset()` is execution's, moved, returning `impl PathGlobsUseCase`. Callers are
generic over `C: CorpusPort` and `P: PathGlobsUseCase`, never `dyn`. Only an edge calls a factory; the SDK and the command
line hand inbound/lint a closure that makes the corpus.

### 5f. No Option (owner, 28 Nov)
Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a configuration ocnern like that" / "optional is moronic". The draft had two `Option`s in its public lines; each is now a type that names its cases.
- **`CorpusEntry.stamp: Option<Stamp>`** meant two different entries: a path of a `Listed` inventory that nothing has
  looked at (`None`; no syscall, row 51), and an entry with a stamp from a walk, a `stat` or a given file (`Some`). It is now
  `enum CorpusEntry { Listed(FilePath), Stamped(StampedEntry) }` with `StampedEntry { path, stamp }`. `read` checks its
  one `fstat` against the entry's stamp only for `Stamped` (decision 5), which is now a match, not an `if let`.
  `PathStat::Found` carries `StampedEntry`, because a `stat` always has a stamp: the type now says what the prose said.
- **`Stamp.identity: Option<FileIdentity>`** was `None` only for a file given as text, which also had no real write or
  change time: main's memory adapter made one up by hashing the bytes into a date,
  `fn written(bytes: &FileBytes) -> Nanoseconds {` (memory/adapter.rs:81), and the tip's cache reads no stamp for a given
  file at all, it hashes its bytes, `let d = if let Some(v) = &source.provided {` (replay/stored.rs:790). So `Stamp` is
  now `{ origin: FileOrigin, size, executable }` with `enum FileOrigin { Disk { identity, modified, changed }, Given }`.
  `Stamp.size` and `Stamp.executable` read as before (the cache's key takes the mode from `Stamp.executable`); the identity
  that groups one path seen under two corpus values, and the two times the cache's trust rule reads
  (`pub fn older_than(self, second: i64) -> bool {` (request_answers.rs:51)), exist only under `FileOrigin::Disk`.
- No other `Option` is in a public line. `PathStat { Found, Missing }` was already a named lookup.

Quoted in this section, one per line:
```
fn written(bytes: &FileBytes) -> Nanoseconds {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/memory/adapter.rs:81
let d = if let Some(v) = &source.provided {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:790
pub fn older_than(self, second: i64) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:51
```

### 5e. What stops being public, and the counts
| Side | Public items in the concept | Stop being public / leave |
|---|---|---|
| main `f4ae3bd802` | 38 (11 + 6 + 21) | [ADV] 19 named in api.txt's `# NO LONGER PUBLIC` (`FileBytes`, `GlobsMatcher`, `Matching`, `MatchCandidate`, `Hits`, `PlatformPath`, `NativeSeparator`, `with_separator`, `input_path`, `separator`, `FileNumber`, `SourceView`, `MatchingPort`, `answer`, the 3 matching methods with their 3 types, `Scenario`, `CASES`); `MatchingFake` is restored as `PathGlobsFake` |
| tip `2a207464c` | 35 + about 14 in the executor | the executor's 14 (`versions`, `Version`, `ReadFailed`, `Source::is_absent`, three `SEEN_*`, `Authority` with `disk`/`with_roots`/`observe`, `Environment` with `new`/`observed`/`physical`, the store's `Stamp`, `host_columns::executable`) leave the executor; the SDK's `PathFilter` was never public |
| drafted | [owner 28 Nov] 44 (42 before the no-Option pass, 36 before the adversarial review) | |

`FileNumber` is named by nothing outside `values` at the tip (word grep); `SourceView` serves findings' line starts (core's
`finish`, lint's `coordinates`), not files; both leave this concept.

[ADV] Quoted for the adversarial review's changes in this section, one per line:
```
if !matches!(request.corpus, Corpus::Walked) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:28
if count <= 1  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:81
failed: Some(ReadFailed { reason: error.to_string(), missing: error.kind() == std::io::ErrorKind::NotFound }),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:768
self.batch.schedule.listed(&root, physical, &p.0, &reader, &own).map_err(|refusal| execution(refusal.to_string()))?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:471
if let Some(&state) = memo.1.get(path) { return state; }  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:622
if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642
let state = if self.beside_paths.contains(path) {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:336
let files: Arc<dyn corpus::interface::CorpusPort> = match reading {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:141
fn matches(&self, path: &str, empty_matches: bool) -> bool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:77
impl std::fmt::Display for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:39
impl AsRef<str> for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:45
#[error("`{glob}` is not a glob: {reason}")]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:21
let read = std::io::Read::take(&file, before.size.0.saturating_add(1))  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:293
for group in by_path.values() {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:996
```

### 5t. Tastemaker (TM 28 Nov, bead ryo-fmx3.1.13.23.4.104)

Every line obeys the rules of tm-rules.md that reach this crate (`crate-corpus`, `nu-hex-corpus`, `idiomatic-rust`; tm-entries.md):
rows V13, V26, V41, V63, V64, V67 (corpus' part) and V75 FIXED.

- **Path globs are a port** (V26, V41, V64): `PathGlobsPort` (`compile`, `parse`, `select`, unchanged) with one adapter,
  `PathGlobsGlobsetAdapter` in `src/outbound/path_globs/adapters/globset/adapter.rs`, built by `ryo_corpus::outbound::path_globs::factory::globset()`; its contract
  sits beside the port (`ryo_corpus::outbound::path_globs::fixtures::contract::check`, was `ryo_corpus::fixtures::globs::check`). A port may offer several calls;
  lint holds it as `Arc<dyn PathGlobsPort>`.
- **Two corpus adapters** (V63): `CorpusIgnoreAdapter` and `CorpusMemoryAdapter`, pub(crate); `ryo_corpus::outbound::corpus::factory::ignore(..)` and
  `ryo_corpus::outbound::corpus::factory::memory(..)` return `impl CorpusPort`; the public `CorpusAdapter` goes. No flat factory (`factory-calls`, V67).
- **`PathGlobsError`** in the port's `errors.rs` (one enum, `PathGlobsError::Refused { glob: GlobSchema, reason: GlobRefusal }`), since a
  `<Name>SchemaError` name is written only in a `schemas.rs` (`schema-confined`) and the port's calls return it.
- **`TryFrom<GlobSchema> for Glob`** in `src/outbound/path_globs/schemas.rs` (`validation-at-edges`, V75); `AsRef<str>` goes.
- **No bare text, integer or `Arc`** (V13; errors too, owner): `CorpusError` names the `FilePath` and an `InputReadFailure`;
  `FileIdentity { device: DeviceNumber, inode: InodeNumber }`; `CorpusFile.bytes` and `FileVersion.bytes` are `FileBytes`, which keeps the
  tip's sharing behind a private field (perf row 50) and lends `bytes() -> ByteSlice`.

**Files (TM 28 Nov; TM 29 Nov: full paths, so the stub layout places each type where named, and the `TryFrom` in `schemas.rs` by its listing's `[FILE ..]` tag; stubs-specs.tsv).**
[changed: REVIEW 29 Nov: D2, D4, A2: this list now matches moves.tsv; it named `outbound/corpus/interface.rs` (`CorpusPort`), "the two ports" in lib.rs, `ListedNumber` (lint's) and the contract under `outbound/corpus/fixtures/`]
- `src/lib.rs`: `pub mod outbound; #[cfg(test)] mod cases;` and the flat re-exports of the types, the errors and `FileBytes`; `src/cases.rs` (the case harness). [changed: FIXES 29 Nov (pick 5's fix applied to corpus): no `inbound` module: the use case's files (`src/inbound.rs`, `src/inbound/use_cases.rs`, `src/inbound/use_cases/corpus.rs`, `.../corpus/interface.rs`, `.../corpus/fixtures.rs`, `.../corpus/fixtures/contract.rs`) become the port's, below]
- `src/outbound.rs`, `src/outbound/corpus.rs` (`pub mod interface; pub mod types; pub mod errors; pub mod factory; pub mod adapters; #[cfg(any(test, feature = "fixtures"))] pub mod fixtures;`) [changed: FIXES 29 Nov: + `interface`: the port `CorpusPort` sits here, as on main (f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:10); was "no interface: the adapters answer the use case"], `src/outbound/corpus/interface.rs` (`CorpusPort`), `src/outbound/corpus/fixtures.rs` (`pub mod contract; pub mod fake;`), `src/outbound/corpus/fixtures/contract.rs` (`check`: the cases every implementer of the port runs), `src/outbound/corpus/types.rs` (`CorpusEntry`, `CorpusFile`, `CorpusInput`, `CorpusInventory`,
  `CorpusListing`, `ExecutablePermission`, `FileIdentity`, `DeviceNumber`, `InodeNumber`, `FileOrigin`, `FileSize`, `FileVersion`, `InputReadFailure`,
  `Nanoseconds`, `PathStat`, `SkippedDirectories`, `Stamp`, `StampedEntry`, and `CorpusPoint` [changed: RECHECK 29 Nov: D2: PROFILING 29 Nov's point type]), behaviour value `corpus/types/file_bytes.rs` +
  `file_bytes/value.rs` + `file_bytes/value_test.rs` (`FileBytes`), `corpus/errors.rs` (`CorpusError`), `corpus/factory.rs` (`ignore`, `memory`),
  `corpus/adapters.rs`, `corpus/adapters/{ignore,memory}.rs`, `corpus/adapters/{ignore,memory}/adapter.rs` + `adapter_test.rs` + `constants.rs`,
  `corpus/adapters/ignore/types.rs` (`BytesRead`, `Stability`, the private `PlatformPath`, and two trait impls that keep adapter.rs under the
  400-line `file-length` budget: `impl From<&std::fs::Metadata> for Stamp` and `impl From<PlatformPath<'_>> for FilePath`),
  `corpus/adapters/ignore/fixtures.rs` + `fixtures/**` (test repositories), `corpus/fixtures.rs` (`pub mod fake;`), `corpus/fixtures/fake.rs` (`CorpusFake`) + `fake_test.rs`.
- `benches/performance.rs`, `benches/performance/corpus/bench.rs`; `tests/points.rs` (`corpus_enters_every_point`, `a_listed_inventory_enters_no_walk_point`), `tests/allocation.rs` (`inventory_and_read_allocations_per_file_do_not_grow_with_n`) [changed: RECHECK 29 Nov: D2: the test files tests.tsv names]
- [changed: DATAFLOW 29 Nov: this bullet is lint's now (its sheet's Files paragraph, section 5df); kept as the record] `path_globs.rs`, `path_globs/interface.rs` (the port), `path_globs/types.rs` (the glob types),
  `path_globs/errors.rs`, `path_globs/schemas.rs` + `schemas_test.rs` (the conversion), `path_globs/factory.rs`
  (globset), `path_globs/adapters.rs`, `path_globs/adapters/globset/adapter.rs` + `adapter_test.rs`, `path_globs/fixtures/fake.rs` (the fake),
  `path_globs/fixtures/contract.rs` (the cases).

**Surface (SURFACE 28 Nov, bead ryo-fmx3.1.13.23.4.115).** [changed: REVIEW 29 Nov: A1, A7: today 52 public lines (47 USE CASES, 0 PORTS, 5 FACTORIES): DATAFLOW 29 Nov took the path globs to lint, and the review moved `check` beside the use case and `ExecutablePermission`, `FileBytes` to USE CASES; the paragraph below is the record] Owner, 28 Nov: "the ONLY contracts that we should see are the use cases". api.txt now has three sections. Public lines: 71 before, 71 after (53 USE CASES, 2 PORTS, 16 FACTORIES). 0 lines are listed private, each with its reason. Moved: `CorpusPort` and `PathGlobsPort` leave this crate for their one user. Lint declares `ryo_lint::CorpusPort` and `ryo_lint::PathGlobsPort` (same calls), each with an adapter over this crate. This crate offers them as its use cases: `ryo_corpus::inbound::use_cases::corpus::interface::CorpusUseCase` and `..::path_globs::interface::PathGlobsUseCase`. The factories (`ignore`, `memory`, `globset`) answer them. The contract cases (`fixtures::contract::check`) take them, and the fakes stay behind `fixtures`. `FileBytes::bytes` stays: lint reads the bytes a read answers. Nothing goes private.

### 5T2. Tastemaker on the stubs (TM 29 Nov, bead ryo-fmx3.1.13.23.4.138; tm-assets/proof/stubs-specs.tsv)

- `TryFrom<GlobSchema> for Glob` sits in `path_globs/schemas.rs` (`validation-at-edges`), placed by its listing line's `[FILE ..]` tag;
  its input is renamed `GlobSchema` (was `GlobText`) for `schema-name` (a schemas.rs converts from a `<Name>Schema` or `&str`). The
  Files paragraph names full paths, so the stub layout places each type in the file named. Open, a rule's not this sheet's:
  `plugin-schemas` reads a port by its `interface.rs`, and `path_globs/` here answers lint's `PathGlobsPort` (SURFACE 28 Nov).
  [changed: DATAFLOW 29 Nov: settled: the path globs move whole to lint, where `schemas.rs` stands at the port's `interface.rs` and lint's entry lists `path_globs` in `plugins` (section 5df)]

### 5df. Data flow (DATAFLOW 29 Nov, bead ryo-fmx3.1.13.23.4.132; dataflow.md)

Owner, 29 Nov: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes; each api.txt line is tagged `[changed: DATAFLOW 29 Nov: ..]`. Build 139's mechanisms are moved, not redesigned.

- **The path globs leave for lint** (dataflow.md D19; the Tastemaker finding `plugin-schemas`: `src/outbound/path_globs/schemas.rs`
  stood at no port of this crate once SURFACE 28 Nov moved `PathGlobsPort` to lint). The schema alone cannot move:
  `TryFrom<GlobSchema> for Glob` sits with `Glob`, whose field is private, and `Glob` with the calls that compile it,
  which this crate cannot keep without naming lint (a cycle). So `PathGlobsUseCase` (and its `Box<P>` forwarding),
  `Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber`, `PathGlobsError`, `factory::globset()`, the globs
  fake and contract go to lint's `src/outbound/path_globs/` (api.txt, NO LONGER PUBLIC, one line each; moves.tsv and
  tests.tsv rows moved to lint's work order; decision 2's one implementation and decision 4's globs fake hold there).
  `globset` leaves this crate's dependencies. This crate keeps the files: the corpus use case, its two adapters, fake and contract.

## 6. Proof it brings
| Proof | Source | Fate |
|---|---|---|
| the port contract, 5 rows | `fixtures/contract.rs` (both revisions) | **carried**, run by both adapters; restated where `read` returns `FileVersion` and `Missing` is its own answer |
| ignore adapter, 17 rows (`succeeds`, `refuses`) | `adapters/ignore/adapter_test.rs` (both) | **carried**; `a_file_that_is_not_there_is_refused_naming_its_path_once` restated to `CorpusError::Missing` |
| memory adapter, 11 rows | `adapters/memory/adapter_test.rs` (main only) | **restored from main** |
| corpus fake, 2 tests | `fixtures/fake_test.rs` (main only) | **restored from main** (the unstable-read test is the only test of `Unstable`) |
| globs contract, 3 rows; globset adapter, 2 tests | `execution/.../matching/fixtures/contract.rs`, `adapter_test.rs` | **carried**, restated against `PathGlobsUseCase` |
| [ADV] matching fake, 1 test | `execution/.../matching/fixtures/fake_test.rs` (main only) | **restored from main** as `PathGlobsFake` (decision 4) |
| [ADV] a listed inventory makes no syscall; a listed file's stamp and absence come from its read | none | **NEW** (tests.tsv `a_listed_inventory_makes_no_syscall`): a row of the ignore adapter's tests, counted by its `#[cfg(test)]` disk-call counter field (row 51) [changed: REVIEW 29 Nov: I3: was "a counting row in the port contract", which cannot read an adapter's counter] |
| [ADV] a given path observes `File`, a prefix of one `Directory`, without the disk | tip `project_test.rs` (read: no test calls `Authority::observe`, section 11) | **NEW** contract row `a_given_path_is_observed_without_the_disk`, over a given path absent from the disk [changed: REVIEW 29 Nov: I3] |
| `walk_test.rs`, 1 (store directory skipped) | sdk (tip) | stays with the SDK (the skip is the edge's composition) |
| `select` equals a plain scan for literal, prefixed and other sets | none | lint's (DATAFLOW 29 Nov) [changed: REVIEW 29 Nov: was MISSING here] |
| a listed file read once per identity; nothing stats a listed file again | none | **NEW**, split by owner [changed: REVIEW 29 Nov: I3]: this crate's half is `a_path_has_one_identity_under_two_corpus_values` (ignore adapter tests: one `FileOrigin::Disk { identity }` from `stat`, a walk and `read`; no stat of a listed file before its read); the read-once count is the grouping's, application/execute's (review.md, Needs other crates) |
| `observe_entry` asks the disk once per path; `observed` lists exactly those | none | **NEW** (`the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`, ignore adapter tests, its disk-call counter) [changed: REVIEW 29 Nov: I3] |

Mutation table for the new behaviour: answer `Missing` as `Unreadable` (caught by the restated not-there row); stat in
`observe_entry` on every call (caught by the counting row); drop the prefix bound in `select` (caught by the scan-equality
table); hand out a copy instead of the given `Arc` (caught by an `Arc::ptr_eq` row on a given file).

## 7. Perf gains it carries
| Row | What | State | What in this draft keeps it |
|---|---|---|---|
| 50 | file versions shared by inode and content (Ryo workspace: 38,645 shared versions; 23,076,649 duplicate source bytes avoided; `build/tm-int/ONE-PATH.md:129`) | live | [ADV] one corpus value per (root, given files) per call, so requests over one root share it, as they share the tip's root id; the caller reads each (value, path) once, and for one path seen under several values `stat`s each and calls `read` once per `Stamp.identity`, as the tip does (`check_session.rs:782`); `FileVersion.bytes` is an `Arc` shared by every slot. The content half (equal bytes under two identities, keyed with the permission and the project environment, `check_session.rs:799`) stays in execute, comparing `FileVersion.bytes`; it needs no new call |
| 51 | a listed file's absence known from the read made of it (stat-family calls on the Tastemaker check 119,444 -> 57,985; +2.0% CPU removed; `engine/STATE.md:11167`, `:11175`) | live | [ADV] a listed inventory makes no syscall and absence comes only from `read` (`CorpusError::Missing`), exactly the tip's mechanism; `closed_workers.rs:33`, `host_columns.rs:15` and `batch.rs:740` are answered by the read, so the draft makes at most the tip's stats. The check: stat-family syscalls on the Tastemaker check at or below 57,985, on one worker and on many |
| 4 | a project environment only for files whose language uses the project (`perf-gains.tsv` row 4) | live | `CorpusPort::observe_entry` [changed: FIXES 29 Nov: was `CorpusUseCase::observe_entry`] is asked only by a `FileProject` lookup and memoised per path for the value's life; the corpus builds nothing per file, so a file whose language uses no project costs it nothing (the bridge and its "no `FileProject`" choice are execute's and lint's) [changed: REVIEW 29 Nov: F1: was in the work order's PERF only] |
| 10 | keys only when the cache keeps (`perf-gains.tsv` row 10) | live | a read makes no content hash (decision 3); a file's identity is `Stamp.origin`'s `FileOrigin::Disk { identity }`, the one type the cache keys with (it was `Stamp.identity` before the no-Option pass) [changed: REVIEW 29 Nov: F1: was prose below the table only] |
| 55 (SYS 28 Nov: added to perf-gains.tsv by its review) | literal include lists probe the sorted listing (52,833 probes replace 9,416,109 inventory visits; rule checks and path selection 1.879 -> 0.976 CPU-s; `engine/STATE.md:6746`), and prefix ranges where cheaper by count (2,917,414 matcher visits avoided on Ryo; `engine/STATE.md:7130`) | live, in the SDK | `PathGlobsUseCase::select` over a sorted `&[FilePath]`, with `PathGlobs` concrete; **a finding for the perf-gain inventory: a landed gain with no row**  [changed: DATAFLOW 29 Nov: held in lint now, with the path globs (lint sheet 7, section 5df)] |

Gains this crate makes room for: row 10 (whole-call keys) depends on "a request's key computed once per rule text from one
place (the corpus's file identity ...)": the identity is `Stamp.identity`, one type, which the cache sheet uses instead of
its own `Stamp`. Row 2's kept store and row 14's warm store read file stamps; they read them from `PathStat` and `FileVersion`.

**Would have landed inside this crate alone under the draft:** row 51 (all of it), row 50's inode half. **Would still cross:**
row 50's content half (execute), row 10's keying (cache and lint). [changed: REVIEW 29 Nov: H2: the literal probe and the prefix
ranges (row 55) are lint's since DATAFLOW 29 Nov]

**A risk the draft must not carry in:** main's ignore adapter reads with an `fstat` before and after
(`let before = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;` (ignore/adapter.rs:285),
`let after = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;` (ignore/adapter.rs:296)), where the tip's `std::fs::read`
makes one. Taken verbatim it adds a stat per file and undoes part of row 51. [ADV] The adapter makes one `fstat` and checks
it against the bytes read (it reads one byte past the size, `adapter.rs:293`) and against the entry's stamp when the entry
has one (walked or `stat`ed); the syscall count above is the gate. The same risk, larger, was in the first draft's listed
inventory (main's `fn listed(`, a stat per listed file per request): withdrawn by the adversarial review.

[ADV] **Room this crate keeps for itself (aim 3).** Both the tip and the draft read into a `Vec` and copy it into
`Arc<[u8]>` (`check_session.rs:744`); reading straight into an `Arc<[u8]>` sized from the `fstat` saves one copy per file,
and a sharded memo for `observe_entry` in place of the one `Mutex` would cut lock contention between workers. Both would
land inside corpus alone; neither is drafted or measured.

Quoted in this section, one per line:
```
let before = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:285
let after = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:296
```

## 8. Benchmarks that cover it
| Benchmark | What it calls in this concept today | After the draft |
|---|---|---|
| `crates/ryo/crates/core/benches/performance/corpus/bench.rs` (divan; main and tip) | `fn inventory_and_read(bencher: divan::Bencher<'_, '_>, variant: Variant) {` (corpus/bench.rs:57), over `factory::ignore`, `let inventory = adapter.inventory().expect("the tree is listed");` (corpus/bench.rs:69) and `adapter.read(entry, &mut buffer).expect("the file is read");` (corpus/bench.rs:77); one variant (main had `Memory` too) | moves into this crate (`benches/performance/corpus`); the same 200-file tree, list and read every file; `read` returns a `FileVersion` instead of filling the buffer; the `Memory` variant restored. No Asymptote lock names it on either revision |
| Ruff, Oxlint and Clippy linter benchmarks (the `vec`, `vec_ts`, `vec_rust` images, `crates/ryo/crates/executor/benches/lint_image`) | nothing of the port: the image sends `corpus: sdk::Corpus::Listed(request.files.into_iter().map(sdk::RelativePath).collect()),` (lint_image/main.rs:128) and the executor reads the files with `std::fs::read` | the SDK builds `factory::ignore(.., CorpusListing::Listed(..), ..)`; lint reads each file through `CorpusPort::read`. What they measure is unchanged; their CPU, peak and the stat count are the check that the read path costs no more |
| the Tastemaker check (`crates/tastemaker/benchmarks/project`, image `tm`) | the SDK's `walk.rs` (Walked), `PathFilter` (selection), the executor's reads; rows 50, 51 and the selection gain were measured here | the SDK's walk uses `factory::ignore` as today; selection is `PathGlobsUseCase::select`; reads as above. The one-worker CPU cell and the stat count (57,985) are the check |
| `benchmark` crate (`benchmark-collector`), `benchmark_contracts`, the retention matrix | nothing (their "corpus" is a benchmark project, a different word; no file names `CorpusPort` or `corpus::factory`) | unchanged |

Quoted in this section, one per line:
```
fn inventory_and_read(bencher: divan::Bencher<'_, '_>, variant: Variant) {  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:57
let inventory = adapter.inventory().expect("the tree is listed");  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:69
adapter.read(entry, &mut buffer).expect("the file is read");  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:77
corpus: sdk::Corpus::Listed(request.files.into_iter().map(sdk::RelativePath).collect()),  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:128
```

## 9. Checks
IMPORTS: language, measure
[changed: PROFILING 29 Nov: IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments` (profiling-beads/; PATTERN.md section 9)]
CROSSED: per file
- **Imports.** [changed: RECHECK 29 Nov: D5: and `measure`, the injected kit (the IMPORTS line above)] `language` only, for `FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState` and
  `GivenProjectInventory` (main's corpus already imports them from `ryo_language`). outbound/language's drafted
  `IMPORTS: table, symbols, relations, operators, store` does not name corpus, so there is no cycle. This is an
  outbound -> outbound import: Appendix A section 2 and `checks/check-graph.py` allow it; the plan's section 4 and the common
  brief (8.1) say "outbound and languages import domain" only. Review B10 asks the owner to ratify "same-layer imports
  allowed when acyclic" or remove the edge; the draft follows the ratification (decision 1).
- **No layout word, no I/O type** in a signature (`std::fs::Metadata`, `std::io::Error` stay inside the adapters; errors are
  text). `std::sync::Arc<[u8]>` in `FileVersion` and `CorpusFile` is a sharing decision the whole run already makes, not a
  table layout.
- **How often it is crossed.** [ADV] A corpus value: once per distinct (root, given files) per call. `inventory`: once per
  request (Walked or Listed; a listed one makes no syscall). `read`: once per file version, inside the worker that scans it
  (as the tip reads inside `visit`, `check_session.rs:996`). `stat`: per path the store checks on a warm run, and per member
  when one path is seen under several values or files are sharded. `observe_entry`: per project lookup, memoised, no
  allocation. `select`: once per distinct (listing, include, exclude) per request, memoised by lint. Never per row or per
  cell. Generic over the adapter type (`CorpusAdapter` matches once per call).
- **Enforcement.** Cargo: only an edge depends on `ryo_corpus`'s factories; the executor and lint lose `std::fs` reads of
  source files, held by nu-hex's `idiomatic.arch/io-at-boundary` (tm-rules.md:162: no file system outside `**/adapters/**`)
  and the work order's `git grep` [changed: REVIEW 29 Nov: E4: was "an `io-at-boundary`-style rule would hold it; not checked"].
  Proposed entries: `crate-corpus`, `nu-hex-corpus`.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)
1. **Where the file words live, and whether outbound may import outbound (review B10).** Example: `CorpusPort::stat`
   takes `&FilePath`, which is `ryo_language`'s (main imports it at `interface.rs` line 5), and the language sheet keeps
   `FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState` as its own. Why: Appendix A 2 and the graph check let
   outbound import outbound; plan 4 and 8.1 do not. (A) corpus imports language, as main does (drafted; the bridge
   `impl FileProject` goes to execute). (B) the five words move down to domain/relations (which already owns `FileId` and the
   `filesystem_*` relations) and both outbound crates import domain only. What we get: (A) no change to two sheets; (B) the
   stricter rule holds. **Recommend (the review's B10 first option): ratify "same-layer imports allowed when acyclic",
   write it into PLAN section 4, and take A as drafted.** If the owner removes the edge instead, B, which needs the
   relations sheet to take the five words. (The first draft picked B; it changed to follow B10.)
   Accepted 29 Nov (owner: accept all picks for now): `corpus` imports `language`: one outbound crate may import another when there is no loop, written into the plan.
2. **One path-glob implementation, with `select`.** Example: the SDK compiles path globs with its own `globset`
   (`PathFilter::compile`, `call_cache.rs:19`) while `MatchingPort::compile` has no caller and makes every path a
   `dyn Matching` call. Why: two implementations of one concept, and the fast one is private to the SDK. What we get: one
   `PathGlobsUseCase` with the literal probe and the prefix ranges, the SDK free of `globset`, `MatchingPort`,
   `GlobsMatcher`, `Matching`, `Hits` gone. **My pick: yes**, with the scan-equality case table first.
   Accepted 29 Nov (owner: accept all picks for now): one path-glob implementation, the SDK's fast one, with `select` added, the scan-equality tests first.
3. **No content key in `FileVersion`.** Example: Appendix A's `FileVersion { bytes, stamp, content: Key }`; the store hashes
   with blake3 (`request_answers.rs:265`) and row 10 measured per-request hashing at +600 M instructions, unjustified. Why:
   a key computed on every read is paid by runs that keep nothing. (A) no key: the corpus gives identity and bytes, the
   cache hashes what it keeps (drafted). (B) the corpus computes the key on every read. **My pick: A.**
   Accepted 29 Nov (owner: accept all picks for now): a read computes no content hash: the corpus gives identity and bytes, the cache hashes only what it keeps.
4. **Restore the memory adapter and the corpus fake.** Example: `pub fn memory(` (corpus/factory.rs:20) and `pub struct CorpusFake {` (fixtures/fake.rs:14), deleted in `f2d1845a4f` and `35b6eaf0cf`
   because nothing called them. Why: your rule (27 Nov) that a designed contract is not dropped for having no caller; and the
   tip's `Corpus::Given` and `Authority::Given` re-implement it inside the executor (`Source::provided`, `Authority::observe`'s
   `None` arm). What we get: `Given` requests and Tastemaker's `Corpus::Given` go through the port; 4 tests (11 case rows and the
   unstable-read test) and a bench variant back. **My pick: restore.** [ADV] The same rule covers main's `MatchingFake`,
   which the first draft dropped because "the globs have one implementation": restored as `fixtures::fake::PathGlobsFake`
   with its one test.
   Accepted 29 Nov (owner: accept all picks for now): the memory adapter, the corpus fake and the globs fake are restored.
5. **A read checks stability with one `fstat`.** Example: main stamps before and after every read
   (`adapter.rs:285`, `:296`) and reads an unstable file twice; the tip does neither. Why: correctness (a file rewritten
   mid-read is not any version of it) against a syscall per file (row 51's measure). [ADV] A listed file has no inventory
   stamp (section 5b), so the one `fstat` is checked against the bytes read (one byte past the size, `adapter.rs:293`:
   catches a file that grew or shrank) and against the entry's stamp only when there is one (walked or `stat`ed: also
   catches a same-size rewrite). (A) that (drafted); (B) main's before-and-after pair, one more `fstat` per file, which also
   catches a same-size rewrite of a listed file. **My pick: A**; B undoes part of row 51.
   Accepted 29 Nov (owner: accept all picks for now): one `fstat` per read.
6. **[ADV] One corpus value per root and given files, per call; the listing an argument of `inventory`.** Example: the tip
   gives every request of one call over the same root and overlay one root id and one `Environment`
   (`let root = if let Some(id) = self.versions.get(&*key).cloned() {` (session/entry.rs:439)), with one disk memo
   (`pub observations: std::sync::Mutex<(usize, BTreeMap<std::path::PathBuf, l::ObservedEntryState>)>,` (check_session/project.rs:591))
   cleared once per call (`let _ = self.observation_epoch.fetch_add(1, Ordering::Relaxed);` (session/entry.rs:375)); the
   Tastemaker check sends many listed requests per round (`corpus: Corpus::Listed(corpus.to_vec()),` (check/use_case.rs:584)).
   Why: main's `factory::ignore(root, listing, ..)` ties the listing to the value, and lint (review B7) makes one value per
   request, so the memo and the read sharing would be per request. (A) `inventory(&self, CorpusListing)` and one value per
   (root, given files) per call (drafted; lint's factory and step 1 change, adversarial-review.md "Needs other sheets" 1).
   (B) keep main's signature and one value per request: more disk lookups per round, and a shared file version observed
   by whichever request's value reaches it first. **My pick: A.**

Quoted in this section, one per line:
```
pub fn memory(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/factory.rs:20
pub struct CorpusFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/fixtures/fake.rs:14
let root = if let Some(id) = self.versions.get(&*key).cloned() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:439
pub observations: std::sync::Mutex<(usize, BTreeMap<std::path::PathBuf, l::ObservedEntryState>)>,  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:591
let _ = self.observation_epoch.fetch_add(1, Ordering::Relaxed);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:375
corpus: Corpus::Listed(corpus.to_vec()),  @2a207464c:crates/tastemaker/crates/core/src/inbound/use_cases/check/use_case.rs:584
```
   Accepted 29 Nov (owner: accept all picks for now): one corpus value per root per call, the listing passed to `inventory`.

7. **[REVIEW 29 Nov, A2] One use case with five calls, or five use cases?** Example: `CorpusUseCase { inventory, read, stat,
   observe_entry, observed }`; REVIEW-CHECKLIST A2 says one method per use case, and Tastemaker `use-case-methods` admits
   several only for a use case with its `fixtures/contract.rs` beside it (now so: `src/inbound/use_cases/corpus/fixtures/contract.rs`).
   Why: `observe_entry` and `observed` share one memo, and every call shares the value made once per root per call (decision 6,
   build 139's `Environment`, M35); five use cases would be five values or one value behind five traits. (A) one contract use
   case with its contract beside it (drafted). (B) five one-method use cases built by one factory each over a shared inner value.
   **My pick: A**: it moves build 139's one authority as it is; B adds four traits and a sharing scheme no caller asks for.
   Outbound/cache (three calls) is in the same shape.
   Accepted 29 Nov (owner: "sure whatever those look fine"): one use case `CorpusUseCase` keeps its five calls, with its contract beside it; checklist A2 now allows several methods per use case. [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the one use case is now the one port `ryo_corpus::outbound::corpus::interface::CorpusPort`, its five calls and its contract beside it unchanged; lint holds it directly]

## 11. Not checked
- **The syscall arithmetic.** [ADV] With no stat in a listed inventory, the draft's stats are the tip's by construction
  (a read's `fstat`, a `stat` to group or shard), minus those the read answers (`host_columns.rs:15`,
  `closed_workers.rs:33`, `batch.rs:740`); not measured.
- **[ADV] How many project lookups** (`FileProject::entry`) dagster or the Tastemaker check makes: the allocation removed
  from `observe_entry` is argued per lookup, not counted.
- **The content half of row 50.** Whether execute's content grouping can key on `FileVersion.bytes` plus the permission and
  the environment exactly as `check_session.rs:799` does, without the corpus, is argued from the code, not tried. FACT 29 Nov: read `versions` (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:771` to :812): per alias group build 139 stats a disk file and reuses an earlier version of the same (device, inode, environment) without reading it, else reads it and keys (length, a given file's permission, the executable bit, the environment, the bytes). Everything this needs is a corpus value handed over: the entry's `Stamp` (`FileOrigin::Disk { identity }`, `executable`) before `read`, then `FileVersion.bytes`; the environment id is the project memo's (M35). So execute groups with no corpus call of its own, identity first and bytes only for a new identity, as build 139 does. [changed: FACT 29 Nov: was "argued, not tried"]
- **`select`'s exact contract.** [ADV] Settled by `matches(path, empty_matches)` (`call_cache.rs:77-81`): the request's
  filter and the rule's include are both "empty admits all", so the request filter is one more `all_of` set; the call site
  at `entry.rs:630` was still not traced.
- **`Scoped { roots }`.** That the roots are the language request's search scope and not the corpus's is read from
  `Environment`'s `FileProject::roots` (now `FileProject::search_scope() -> &ProjectSearchScope`, the language
  listing's `Declared(roots) | Undeclared`; OWNER 28 Nov no Option), not from every caller of `Authority::with_roots`.
- **The epoch.** [ADV] Read, not traced: the counter is bumped once per lint call (`entry.rs:375`) and environments are
  keyed per (authority, overlay, reader) (`entry.rs:439`), so a corpus value per (root, given files) per call matches it
  (decision 6); a walked corpus is still walked once per request (`inventory(Walked)`), as the tip's `walk.rs` does. FACT 29 Nov: traced: `epoch` bumps the shared `observation_epoch` once per call (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:375`), every `Environment` holds that counter (:430-435), and its physical-entry memo is dropped when the epoch has moved (`check_session/project.rs:604-620`); environments are kept per version id in `self.environments` (:439-444). So the memo lives one call per environment, which a corpus value per (root, given files) per call matches. [changed: FACT 29 Nov: was "read, not traced"]
- **The orphan file** `C/adapters/memory.rs` at the tip (declared by nothing) and whether the tip's `memory/adapter.rs`
  is absent (it is absent from `ls-tree`; the module file is all that is left). FACT 29 Nov: `git ls-tree -r 2a207464c crates/ryo/crates/core/src/outbound/corpus` lists `adapters/memory.rs` and no `adapters/memory/` directory: the module file is the only thing left. [changed: FACT 29 Nov]
- **`project_test.rs`** and the project tests that exercise `Authority::observe`: not read. FACT 29 Nov: `check_session/project_test.rs` has 2 tests, both driving `collect` with `Authority::Given` (`@2a207464c:crates/ryo/crates/executor/src/check_session/project_test.rs:104`), carried in application/project/tests.tsv:71-72; no tip test calls `Authority::observe` (`git grep 'observe('` over `*_test.rs` and `tests/`: only the benchmark's own `observe`). The memo (mechanisms.md M35) has no test of its own at the tip. [changed: FACT 29 Nov: was "not read"]
- **Tastemaker:** which existing rule would hold "no `std::fs` read of a source file outside outbound": nu-hex's `io-at-boundary` (tm-rules.md:162, every `src/**` path of a nu-hex crate outside `**/adapters/**`). [changed: REVIEW 29 Nov: E4: was "not looked up"]
- FACT 29 Nov: **`SourceView`'s new home** is domain/tree's `PlaceBytes`, read by `Locate::place_of` (domain/tree api.txt:223): its only readers at the tip are `core/src/domain/finish/service.rs` and `core/src/inbound/use_cases/lint/coordinates.rs` (`git grep -lw SourceView 2a207464c`), both moved to domain/tree's `locate` concept. [changed: FACT 29 Nov: was "not settled; inbound/lint is a guess"]
- **The perf-gain row** for the path selection (section 7): the figures are quoted from `engine/STATE.md` lines 6746 and
  7130 as written; their commits (`2fd0b6d686`, "Prune SDK glob selection with sorted inventory ranges", and the admission
  batch) were not matched figure by figure. FACT 29 Nov: matched: `engine/STATE.md:6744-6746` gives the literal-list probe on head d778bfa66 (claude/tm-live-admission, 24 Nov 13:11 UTC): 52,833 probes for 9,416,109 inventory visits, rule checks and path selection 1.879 -> 0.976 CPU-s, the commit being 2fd0b6d686 ("Prune SDK glob selection with sorted inventory ranges", 13:14); `:7128-7132` gives the prefix ranges in the admission batch 7e93d8be1 (claude/tm-admission-small, 17:07 UTC): 2,917,414 matcher visits avoided on Ryo, 124,841 on Root; all three commits are in 2a207464c, and section 7's row 55 quotes those figures as written. [changed: FACT 29 Nov: was "not matched"]
- **`ryo_matching`'s own tests** (5 tests, 2 scenario outlines): which rows are path globs and come here was not sorted. FACT 29 Nov: none is a path glob: `ryo_matching` serves RyoQL's matching (users at 2a207464c: the executor's `finish/plan_select.rs` and execution's globset matching port), and all its tests are in domain/operators/tests.tsv:157-161 (tests-coverage.tsv); the SDK's path filter uses `globset` directly (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:6`). [changed: FACT 29 Nov: was "not sorted"]
- **Sheets written beside this one, read only for their lines on corpus.** inbound/lint now names
  `ryo_corpus::ExecutablePermission` and `ryo_corpus::PathGlobsUseCase` (lint api.txt:66, :168): settled. [ADV] Settled
  since: edges/sdk names `ryo_corpus::{ExecutablePermission, Glob, GlobSchemaError}` (sdk api.txt:85, :87, :88), and
  outbound/language lists a top-level `ryo_language::GivenProjectInventory` (language api.txt:178). Open, from the
  adversarial review (its "Needs other sheets"): lint's corpus factory and the place of its reads, execute's "content key",
  cache's 5e line on the digest and its api.txt:92, the sdk and cli closures, scheduler's `par_iter` note.
  outbound/cache reads `FileVersion { bytes, stamp }` and `Stamp.executable` as drafted
  here, and leaves the stamp-trust rules (`older_than`: both times before the run's start) to "the corpus sheet". This sheet
  does not take them: `Stamp` is data, and whether a stamp may vouch for a later run is a keeping policy, the cache's. Not
  agreed between the two sheets.
- **`check-types.py`** [ADV] (run after the adversarial review): 578 types, none defined twice, no name of this listing
  defined nowhere (the opaque adapter is `CorpusAdapter`, because `Corpus` is lint's request enum). `check-quotes.py`
  0 failures, `check-graph.py` 0 failures.

## RECONCILE 29 Nov (bead ryo-fmx3.1.13.23.4.164; the other crates' re-reviews, reconcile.md)

Applied to this crate from the other crates' "Needs other crates" lists. Where a line above says otherwise, this section holds; the listing (api.txt) carries each change in a `[changed: RECONCILE 29 Nov: ..]` tag.

- tm-entries.md: `crate-corpus` drops "and path globs"; tm-violations.md's corpus row is "present". perf-gains rows 10, 50, 51 name `CorpusUseCase::read` (through `ryo_lint::CorpusPort`) and `Stamp.origin`'s `FileOrigin::Disk { identity }`. execute's tests.tsv carries the counting test of build 139's `versions` grouping (item 3). benchmarks' sheet: `ignore(root, beside, skipped)`, `inventory(listing)`, `FileVersion.bytes: FileBytes`. mechanisms.md M35 aligned (the memo here, the `FileProject` bridge execute's). Section 5t's two module files now list their mod lines as code. DECIDED (PICKS 29 Nov, owner: "sure whatever those look fine"; was WAITING) 14.8 (the adapters answering this crate's own use case, item 7) and 15.7.

## FIXES 29 Nov (bead ryo-fmx3.1.13.23.4): the cache's layering fix applied to corpus (pick 5)

[changed: FIXES 29 Nov: was the use case `ryo_corpus::inbound::use_cases::corpus::interface::CorpusUseCase`, which lint wrapped in its own
`ryo_lint::CorpusPort` through a forwarding adapter (`src/outbound/corpus/adapters/corpus/adapter.rs`) and `factory::corpus` (SURFACE 28 Nov)]
- **The problem.** Corpus is an outbound crate: its adapters read the disk. They implemented an inbound use-case trait, and lint
  declared a second trait with the same five calls only to forward to it. That is the cache's problem, which pick 5 settled.
- **The fix, as the cache's.** Corpus declares one port, `ryo_corpus::outbound::corpus::interface::CorpusPort` (main's name and
  place), with the same five calls (`inventory`, `read`, `stat`, `observe_entry`, `observed`) and its contract
  `outbound::corpus::fixtures::contract::check` beside it. The factories `ignore` and `memory` return `impl CorpusPort`. USE
  CASES is empty; the 47 lines it held are the port and the values it reaches, under PORTS.
- **Its callers hold it directly.** Lint's `disk_corpus` and `given_corpus` return `Box<dyn ryo_corpus::outbound::corpus::interface::CorpusPort>`
  (form C: `inventory` once per root, `read` once per file, `observe_entry` once per lookup, as before). The SDK's and the
  command line's closures box `ignore(..)` and `memory(..)` with no wrapper; the probe (`checks/dataflow_paths.py`) does the same.
  Lint's `CorpusPort`, its adapter and its `factory::corpus` are deleted; its recording fake moves to
  `src/inbound/use_cases/lint/fixtures/corpus.rs`, run against this crate's contract.
- **No mechanism changes.** No call, type or crossing moves; one `dyn` hop per call is removed (the forwarding adapter).

## PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166.15; locked spec profiling-beads/15-corpus.md; PATTERN.md section 9)

Takes the kit: `factory::ignore`, `factory::memory` (api.txt, each line tagged `[changed: PROFILING 29 Nov: ..]`). Points: one `<Crate>Point` enum on the listing with `From<..> for PointName`:
- `corpus.inventory` (`Inventory`)
- `corpus.inventory.walk` (`InventoryWalk`)
- `corpus.read` (`Read`)
- `corpus.stat` (`Stat`)
- `corpus.observe_entry` (`ObserveEntry`)
- `corpus.observed` (`Observed`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):
- inventory: one walked entry's metadata: none: per-element
- inventory: a listed path observed (`observed`): none: per-element
- read: the stability check (`agree`): none: per-element
- `FileBytes::bytes` (the bytes lent): none: per-element

Swappable parts injected through `new`: the corpus itself (disk or given).

Landing-gate lines (per-step points):
- `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff. [changed: SIMPLER 29 Nov: owner "simplify it"]
- `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff; the warm cells (P5) hold. [changed: SIMPLER 29 Nov: owner "simplify it"]
