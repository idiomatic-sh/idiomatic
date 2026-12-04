# outbound/corpus

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). Read only through
`git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log|diff`. A quote is one line, two spaces,
`@rev:path:line`.
`C` below is `crates/ryo/crates/core/src/outbound/corpus`; `X` is `crates/ryo/crates/executor/src`.

## 1. Owns

The files a request covers, as the disk or the caller has them.

One thing. Listing them, reading one and telling whether a path is there are three questions about that one set, asked
of one authority, which is why main put them behind one port. The "and" test passes.

## 2. On main (f4ae3bd802)

**Where.** Three homes, 1,036 Rust lines without tests or fixtures, 2,405 with them:

- `core/src/outbound/corpus` (+ `corpus.rs`): 735 lines, the port, two adapters (`ignore` 371 + 19 + 28 lines; `memory`
  170 + 4), errors, types, factory; fixtures `contract.rs` 141, `fake.rs` 124.
- `execution/src/outbound/matching` (+ `matching.rs`): 117 lines, `MatchingPort` and a globset adapter over
  `ryo_matching`.
- `values/src/domain/files` (+ `files.rs`): 184 lines, the data types the port names.
- plus 3 of the 11 methods of `ryo_matching`'s `MatchingUseCase` (the path globs), and the five file words it borrows
  from
  `ryo_language` (`FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState`, `GivenProjectInventory`).

**The contract, word for word.**

```text
/// The files a request covers, behind one port: the contract this crate restores and every disk read moves behind.
pub trait CorpusPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:10
/// Lists a request's files; the listing becomes its argument so one corpus value serves a whole call.
fn inventory(&self) -> Result<CorpusInventory, CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:17
/// Reads one file into a caller buffer; it now returns the bytes shared, so no copy is made.
fn read(&self, entry: &CorpusEntry, into: &mut FileBytes) -> Result<(), CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:25
/// Says whether one path is there, with its stamp; the kept store's warm check asks it instead of the disk.
fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:33
/// Answers a language's project lookup for one path; it now takes a borrowed path so a memo hit allocates nothing.
fn observe_entry(&self, path: &FilePath) -> EntryObservation;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/interface.rs:36
/// Compiles and parses path globs; it goes, because the one path-glob implementation is lint's.
pub trait MatchingPort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:8
/// Compiles a rule's globs into a matcher that makes a dyn call per path; lint's concrete PathGlobs replaces it.
fn compile(&self, globs: &[Glob]) -> Result<GlobsMatcher, MatchingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:14
/// Checks one glob is valid; lint's Glob::try_from refuses a bad glob where it is made instead.
fn parse(&self, glob: &Glob) -> Result<(), MatchingError>;  @f4ae3bd802:crates/ryo/crates/execution/src/outbound/matching/interface.rs:21
/// The matching crate's glob compile, one of three path methods that leave it for lint.
fn compile_globs(&self, globs: &[GlobPattern<'_>]) -> Result<CompiledGlobs, MatchingError>;  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:49
/// The matching crate's glob check, the second path method that leaves it for lint.
fn parse_glob(&self, glob: GlobPattern<'_>) -> Result<(), MatchingError>;  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:55
/// The matching crate's per-path glob match, the third path method; lint's select searches the sorted listing instead.
fn match_globs(&self, globs: &CompiledGlobs, path: &std::path::Path, hits: &mut GlobHits);  @f4ae3bd802:crates/ryo/crates/matching/src/inbound/use_cases/matching/interface.rs:57
```

Types it names: `pub struct CorpusInventory(pub Vec<CorpusInput>);` (corpus/types.rs:7), `pub enum PathStat {`
(corpus/types.rs:16), `pub enum CorpusError {` (corpus/errors.rs:5) (`Unreadable`, `Unstable`, `TooLarge`), and in
values:

```text
/// Whether a file is executable; it fills the filesystem.executable column, so the corpus carries it on every stamp.
pub enum ExecutablePermission {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:10
/// One file of an inventory; it becomes an enum, a listed path with no stamp or one with a stamp, so no stamp is made up.
pub struct CorpusEntry {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:24
/// One inventory entry, readable or refused with the host's reason; the corpus's answer per listed file.
pub enum CorpusInput {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:38
/// A file handed to a factory, beside the disk or as text; its bytes become shared FileBytes.
pub struct CorpusFile {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:64
/// What a request covers, walked or listed; it becomes inventory's argument.
pub enum CorpusListing {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:75
/// A file's bytes as an owned buffer; it becomes a shared handle so one read serves every request.
pub struct FileBytes(pub Vec<u8>);  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:84
/// A compiled glob set behind a dyn matcher; it goes with the second path-glob implementation.
pub struct GlobsMatcher {  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:121
pub matches: Arc<dyn Matching>,  @f4ae3bd802:crates/ryo/crates/values/src/domain/files/types.rs:123
```

**Public items: 38.** core's corpus 11 (`CorpusPort`, `CorpusInventory`, `SkippedDirectories`, `PathStat`,
`CorpusError`,
`factory::{ignore, memory}`, `fixtures::contract::{Scenario, CASES, check}`, `fixtures::fake::CorpusFake`); execution's
matching 6 (`MatchingPort`, `factory::globset`, `fixtures::contract::{CASES, answer, check}`,
`fixtures::fake::MatchingFake`);
values' files 21 (counted by the regex `^\s*pub (trait|struct|enum|fn|type|const) +` over the three directories).

**Implementors.** `CorpusIgnoreAdapter` (the disk; a parallel `ignore` walk, `builder.build_parallel().run(|| {`
(ignore/adapter.rs:106); a listing stats each named path
in parallel, `fn listed(` (ignore/adapter.rs:159); a read
is stable or read once more, `for _ in 0_i32..2_i32 {` (ignore/adapter.rs:280), with an `fstat` before and after
it), `CorpusMemoryAdapter` (files given as text, and the host's `GivenProjectInventory`), `CorpusFake`. `MatchingPort`:
`MatchingGlobsetAdapter`, `MatchingFake`.

**Callers (files per crate, by `git grep -l "CorpusPort|corpus::factory|outbound::corpus"`, tests included).** core 43
(the lint use case `corpus: Arc<dyn CorpusPort>`; `FileAnalysis` reads every file through it,
`if let Err(error) = self.corpus.read(file, &mut worker.tables.bytes) {` (file_analysis/service.rs:204); storing lists
it
`.map(|inventory| inventory.0)` (storing/service.rs:125); project
context stats consulted paths `.any(|path| !matches!(corpus.stat(path), Ok(PathStat::Missing)))`
(project_context/service.rs:132); cross-file is built over it
`pub fn new(corpus: Arc<dyn CorpusPort>, publication: Arc<dyn PublicationUseCase>) -> Self {`
(cross_file/service.rs:62)); sdk 3 (the composition builds
`Arc::new(corpus::factory::ignore(root, listing, beside, skipped))` (lint/composition.rs:143) or
`Arc::new(corpus::factory::memory(files, inventory))` (lint/composition.rs:146)); cli 7. `MatchingPort`: core's lint
compiles each rule's placement globs once per request, `matching: &dyn MatchingPort,` (lint/service.rs:82),
`.compile(&placement.globs)` (lint/service.rs:90); the SDK parses each glob of a request.

**Proof.** 9 `#[test]`: ignore adapter 2 (`succeeds`, `refuses`) over 17 case rows, memory adapter 2 over 11 rows, the
fake
2, the globset adapter 2, the matching fake 1. The port contract, 5 rows every adapter runs
(`pub fn check(adapter: &impl CorpusPort) {` (fixtures/contract.rs:81)):
`every_file_listed_reads_back_with_the_size_listed`, `every_file_listed_stats_as_it_is_listed`,
`a_path_where_no_file_is_stats_as_none`, `every_file_listed_is_observed_as_a_file`,
`a_file_that_is_not_listed_is_refused`.
The globs contract, 3 rows (`a_star_crosses_no_slash_and_two_stars_cross_any`,
`a_path_that_matches_nothing_has_no_hits`,
`a_glob_that_is_not_one_is_refused`). `ryo_matching` adds 5 tests and 2 scenario outlines, shared with the regex and
text
globs. One divan bench (section 8).

**Tastemaker entries.** None names the concept (`git grep -i corpus` over `crates/ryo/tastemaker.toml` and
`crates/ryo/tastemaker/` finds only the allocation test's description and two changelogs).

Quoted in this section, one per line:

```text
/// The files of one request, the answer of inventory; kept as the port's list type.
pub struct CorpusInventory(pub Vec<CorpusInput>);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/types.rs:7
/// The answer of stat, found or missing; Found now always carries a stamp.
pub enum PathStat {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/types.rs:16
/// Why a read failed; Missing joins it so absence comes from the read itself, with the host's text.
pub enum CorpusError {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/errors.rs:5
builder.build_parallel().run(|| {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:106
/// Main's stat of every listed path; it goes, because a listed inventory makes no syscall (perf row 51).
fn listed(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:159
for _ in 0_i32..2_i32 {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:280
if let Err(error) = self.corpus.read(file, &mut worker.tables.bytes) {  @f4ae3bd802:crates/ryo/crates/core/src/application/file_analysis/service.rs:204
.map(|inventory| inventory.0)  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:125
.any(|path| !matches!(corpus.stat(path), Ok(PathStat::Missing)))  @f4ae3bd802:crates/ryo/crates/core/src/application/project_context/service.rs:132
/// Cross-file analysis built over the port on main; it shows the run once read files through the corpus.
pub fn new(corpus: Arc<dyn CorpusPort>, publication: Arc<dyn PublicationUseCase>) -> Self {  @f4ae3bd802:crates/ryo/crates/core/src/application/cross_file/service.rs:62
Arc::new(corpus::factory::ignore(root, listing, beside, skipped))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:143
Arc::new(corpus::factory::memory(files, inventory))  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:146
matching: &dyn MatchingPort,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/service.rs:82
.compile(&placement.globs)  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/service.rs:90
/// The cases every implementation of the port runs; kept beside the port, run by both adapters and the fake.
pub fn check(adapter: &impl CorpusPort) {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/fixtures/contract.rs:81
```

## 3. On the perf branch (2a207464c)

**Where.** The designed homes are still there and shrank: core's corpus 551 lines without tests (541 + 10; the memory
adapter, its factory function, the fake and their 361 test lines deleted; an orphan 7-line `adapters/memory.rs` is left
that
nothing declares, `pub(crate) mod adapter;` (adapters/memory.rs:3)),
execution's matching 117 (the fake deleted), values' files 184 (unchanged: `git diff --stat` empty). The port's text is
unchanged (`git diff` of `interface.rs`, `types.rs`, `errors.rs`: empty):

```text
/// Build 139's read, unchanged from main and called by nothing in the run; the corpus becomes the run's one reader again.
fn read(&self, entry: &CorpusEntry, into: &mut FileBytes) -> Result<(), CorpusError>;  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/interface.rs:25
/// Builds the disk corpus over one root; it now takes the kit and leaves the listing to inventory.
pub fn ignore(  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/factory.rs:9
```

**Public items: 35** in those homes (9 + 5 + 21), plus about 14 public items of the concept in the executor (below).

**Who calls the port: one file.** The SDK walks a `Corpus::Walked` request and hands the executor a list:

```text
let walk = ryo_core::outbound::corpus::factory::ignore(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:38
let inventory = walk.inventory().map_err(|error| LintError::Io { what: Port::Corpus, reason: error.to_string() })?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:44
```

`read`, `stat` and `observe_entry` have no caller outside the adapter's own tests. The cli names only
`SkippedDirectories` (4 files). `MatchingPort::compile` has no product caller; only `parse` is called,
`match super::composition::build_matching().parse(&CoreGlob(text.into())) {` (lint/schemas.rs:45).

**What the run actually calls: the executor's own disk reads, in seven places.**

- Reading: `pub fn versions<'s>(` (src/check_session.rs:726), one call per group of
  sources that share a relative path across roots: alone,
  `let bytes: Arc<[u8]> = std::fs::read(path)?.into();` (src/check_session.rs:744);
  in a group, stat, key by identity, read once:

  ```text
  let meta = std::fs::metadata(&path)?;  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:782
  let inode = (meta.dev(), meta.ino(), src.environment.as_ref().map(|e| &e.id));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:783
  Arc::from(std::fs::read(path)?),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:789
  let key = (data.len(), src.provided.as_ref().map(|_| src.permission), perm, src.environment.as_ref().map(|e| &e.id), Arc::clone(&data));  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:799
  ```

  Files given as text skip the disk: `pub provided: Option<Arc<[u8]>>,` (src/check_session.rs:189). Its answers:
  `pub struct Version<'s> {` (src/check_session.rs:707), `pub struct ReadFailed {` (src/check_session.rs:718) (`reason`,
  `missing`).
- Absence: each source remembers what its read found, `pub seen: std::sync::atomic::AtomicU8,`
  (src/check_session.rs:191), `fn saw(&self, read: &std::io::Result<()>) {` (src/check_session.rs:217), and `pub fn
  is_absent(&self) -> bool {` (src/check_session.rs:200) asks the disk only of a file no read reached,
  `let absent = std::fs::metadata(Path::new(&*self.root).join(&self.path))` (src/check_session.rs:209); its one caller,
  `Some(&id) => schedule.sources[id].is_absent(),` (replay/closed_workers.rs:32), still stats paths no source holds,
  `None => std::fs::metadata(std::path::Path::new(&**root).join(path))` (replay/closed_workers.rs:33).
- Sizes for shard weights, one stat per file:
  `std::fs::metadata(Path::new(src.root.as_ref()).join(&src.path))` (check_session/worker.rs:117).
- A refusal's text, by opening the file again:
  `std::fs::File::open(std::path::Path::new(&*self.schedule.sources[slot].root).join(&self.schedule.sources[slot].path))`
  (replay/batch.rs:740).
- The executable bit, one stat per file for `filesystem.executable`:
  `Ok(std::fs::metadata(path)?.permissions().mode() & 0o111 != 0)` (src/host_columns.rs:15).
- The project's entries: `pub enum Authority {` (check_session/project.rs:284)
  (`Given`, `Disk`, `Scoped`), `pub fn observe(&self, files: &[l::FilePath], path: l::FilePath) -> EntryObservation {`
  (check_session/project.rs:313), which on disk is
  `Some(root) => match std::fs::metadata(Path::new(root).join(&*path)) {` (check_session/project.rs:327) (main's
  `observe_entry` again, line for line);
  memoised per admission epoch in `pub struct Environment {` (check_session/project.rs:583) by
  `pub fn physical(&self, path: &Path) -> l::ObservedEntryState {` (check_session/project.rs:615), listed for the store
  by
  `pub fn observed(&self, mut read: impl FnMut(&Path, l::ObservedEntryState)) {` (check_session/project.rs:603), and
  lent to languages through
  `impl l::FileProject for Environment {` (check_session/project.rs:629).
- The project root, checked by `collect` before it reads the project, with the host's text in the refusal:
  `let entry = std::fs::metadata(root)` (check_session/project.rs:414), then
  `.map_err(|e| format!("unavailable project root {root}: {e}"))?;` (check_session/project.rs:415) and
  `return Err(format!("project root is not a directory: {root}").into());` (check_session/project.rs:417). It is
  `CorpusPort::root` (spec.md decision 10); lint words the two refusals and hands them to project (PM ruling R3).

And an eighth, in the kept store (outbound/cache's sheet): `pub struct Stamp {` (stored/request_answers.rs:29), built by
`pub fn from_metadata(m: &fs::Metadata) -> Self {` (stored/request_answers.rs:38), and
`pub fn observe(&mut self, p: &Path, mode: Probe) -> Option<Key> {` (stored/request_answers.rs:202), which stats
(`fs::metadata(p).ok()?` (stored/request_answers.rs:220)),
opens and reads (`let f = fs::File::open(p).ok()?;` (stored/request_answers.rs:222)) and hashes
(`let digest = *blake3::hash(&self.buffer).as_bytes();` (stored/request_answers.rs:265)) on its own.

**Path globs: a second implementation in the SDK**, with its own `globset` dependency (added to `sdk/Cargo.toml` on the
tip):

```text
/// The SDK's fast path-glob set (literal probe, prefix ranges); it becomes lint's PathGlobs, the one implementation.
pub(super) enum PathFilter {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:13
/// Compiles the SDK's path-glob set; it moves to lint with the set.
pub(super) fn compile(names: &[sdk::Glob]) -> Result<Self, String> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:19
/// Finds the ranges of a sorted listing a fixed prefix covers; the measured speed of selection, kept in lint.
fn prefix_ranges(&self, inventory: &[String]) -> Option<Vec<std::ops::Range<usize>>> {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:55
/// Picks the files a rule's globs name from the sorted listing; becomes lint's select.
pub(super) fn files(  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:161
.filter(|p| inventory.binary_search_by(|v| v.as_str().cmp(p)).is_ok())  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:185
let matcher = PathFilter::compile(names)?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:306
```

Literal include lists probe the sorted listing; patterns with a fixed prefix search ranges of it; anything else scans.

**Proof.** 4 `#[test]` in the designed homes (ignore adapter 2 over the same 17 rows; globset adapter 2), the port
contract's
5 rows (now run by one adapter), the globs contract's 3 rows, and `walk_test.rs` 1 (the store-directory skip). Nothing
tests
`versions`, `is_absent`, `Authority::observe` or `PathFilter` as a contract; `project_test.rs` exists beside
`project.rs`
(not read). read: 2 tests over `Authority::Given`, carried by application/project (section 11).

Quoted in this section, one per line:

```text
pub(crate) mod adapter;  @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/memory.rs:3
match super::composition::build_matching().parse(&CoreGlob(text.into())) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:45
/// Build 139's own file reads, grouped by path; their disk part becomes CorpusPort::read, the grouping stays with execute.
pub fn versions<'s>(  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:726
let bytes: Arc<[u8]> = std::fs::read(path)?.into();  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:744
pub provided: Option<Arc<[u8]>>,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:189
/// One file version as build 139's executor holds it; it becomes FileVersion.
pub struct Version<'s> {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:707
/// A failed read with the host's reason and whether the file was missing; it becomes CorpusError::Missing and Unreadable.
pub struct ReadFailed {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:718
pub seen: std::sync::atomic::AtomicU8,  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:191
/// Records what a read found about a file's presence; absence now comes from the corpus read itself.
fn saw(&self, read: &std::io::Result<()>) {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:217
/// Asks the disk whether a file no read reached is absent; replaced by CorpusError::Missing from the read.
pub fn is_absent(&self) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:200
let absent = std::fs::metadata(Path::new(&*self.root).join(&self.path))  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:209
Some(&id) => schedule.sources[id].is_absent(),  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:32
None => std::fs::metadata(std::path::Path::new(&**root).join(path))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:33
std::fs::metadata(Path::new(src.root.as_ref()).join(&src.path))  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:117
std::fs::File::open(std::path::Path::new(&*self.schedule.sources[slot].root).join(&self.schedule.sources[slot].path))  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:740
Ok(std::fs::metadata(path)?.permissions().mode() & 0o111 != 0)  @2a207464c:crates/ryo/crates/executor/src/host_columns.rs:15
/// Who answers a project lookup: given files, the disk, or scoped roots; Given and Disk become the two adapters.
pub enum Authority {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:284
/// Answers whether a path is a file or directory, given or on disk; it becomes observe_entry.
pub fn observe(&self, files: &[l::FilePath], path: l::FilePath) -> EntryObservation {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:313
Some(root) => match std::fs::metadata(Path::new(root).join(&*path)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:327
/// The per-call environment holding the disk memo; its memo becomes the corpus value's, its FileProject bridge lint's.
pub struct Environment {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:583
/// Looks a path up on disk once and remembers it; the memo behind observe_entry.
pub fn physical(&self, path: &Path) -> l::ObservedEntryState {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:615
/// Lists every path the disk was asked about, for the kept store's proof; it becomes observed.
pub fn observed(&self, mut read: impl FnMut(&Path, l::ObservedEntryState)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:603
impl l::FileProject for Environment {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:629
/// The project root check of collect; it becomes CorpusPort::root, its two refusals worded by lint.
let entry = std::fs::metadata(root)  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:414
.map_err(|e| format!("unavailable project root {root}: {e}"))?;  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:415
return Err(format!("project root is not a directory: {root}").into());  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:417
/// The kept store's file stamp; it becomes the corpus's Stamp, its hashing staying with the cache.
pub struct Stamp {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:29
/// Builds a stamp from file metadata; the disk adapter builds Stamp the same way from its one fstat.
pub fn from_metadata(m: &fs::Metadata) -> Self {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:38
/// The kept store's own stat, read and hash of a path; its disk part moves behind the corpus.
pub fn observe(&mut self, p: &Path, mode: Probe) -> Option<Key> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:202
fs::metadata(p).ok()?  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:220
let f = fs::File::open(p).ok()?;  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:222
let digest = *blake3::hash(&self.buffer).as_bytes();  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:265
```

## 4. What changed between them

- **Removed:** the memory adapter, its factory function, the corpus fake, their tests (`f2d1845a4f`: "the lint store
  port
  is deleted ... and the memory corpus adapter with it"); the matching fake and the corpus fake's fixtures
  (`35b6eaf0cf`:
  "delete what audit B lists (modules nothing calls ...)"). The memory adapter is a designed contract dropped because
  nothing called it, the case the owner forbade; the bench lost its second variant with it,
  `Self::Memory => Box::new(memory(files.to_vec(), GivenProjectInventory::default())),` (corpus/bench.rs:44).
- **Bypassed, not changed:** the port is intact but the run reads, stats and observes the disk from the executor
  (section
  3). The inode and content sharing came with `ec0f8b6c7d` ("Share bound programs, file versions and rule-file answers
  across a check", not on main); the absence-from-the-read with `eb28df5638` (build 136). The path-glob
  selection moved into the SDK with the session glue (`ce8077f9af`, `5094c6add3`); its literal probe and prefix ranges
  were
  measured (section 7).
- **Added:** nothing to the port. The executor's reads use `Arc<[u8]>` where the port fills a caller buffer.
- **Lost that should not have been:** the memory adapter and its 11 case rows, the corpus fake and its "a file that
  changes
  while it is read is refused as unstable" test, the matching fake; the read-stability check (main reads twice and
  refuses
  an unstable file; the tip's `std::fs::read` takes whatever it gets); one place that reads the disk (the tip reads it
  in eight).

Quoted in this section, one per line:

```text
Self::Memory => Box::new(memory(files.to_vec(), GivenProjectInventory::default())),  @f4ae3bd802:crates/ryo/crates/core/benches/performance/corpus/bench.rs:44
```

## 5. The drafted public interface        (explains every line of api.txt that is changed or new)

`api.txt` beside this sheet has **73 public lines** (14 USE CASES: `CorpusPoint`; 53 PORTS: `CorpusPort` and the values
it reaches; 6 FACTORIES), against 38 public items on main and 35 + about 14 on the tip. The path globs are lint's (5df).

### 5a. The claim it starts from, checked

The plan's first draft drafts `CorpusPort { inventory, read -> FileVersion, stat, observe_entry }`,
`FileVersion { bytes: Arc<[u8]>, stamp: Stamp, content: Key }` and `GlobsUseCase { compile, parse }`. Checked against
the code:

- The four port methods are main's verbatim (`interface.rs:17, 25, 33, 36`), unchanged on the tip. Kept, `read` changed.
- `content: Key` is **not** carried. `Key` is the kept store's (`stored::Key`, a blake3 digest), and hashing every read
  is the
  cost perf row 10 measured as unjustified (+600 M instructions). The tip keys a version by identity and bytes, not by a
  hash (`check_session.rs:783`, `:799`). Decision 3.
- `GlobsUseCase { compile, parse }` is not enough for its one real caller: the tip's selection is `CallCache::files`
  over a
  sorted listing, and its speed is the listing search, not the compile. `select` is added; the trait is named
  `PathGlobsUseCase` so it is not read as the text globs operators owns (`Function::GlobAny`). Decision 2; it is lint's
  `PathGlobsPort` now (5df).
- The plan's first draft puts the executor's `versions` and the store's stamps behind the port. Checked: the disk part
  goes behind it;
  the slot grouping inside `versions` (`aliases`, `FilePrograms::admit`, the `environment.id` in the key) is inbound/lint's,
  because it is about which answers a version serves, not about files.

### 5b. The port

```text
/// The port every disk read goes through; main's name and place, held by lint as Box<dyn CorpusPort>.
pub trait CorpusPort: Send + Sync {                                        @main
    /// Lists one request's files; the listing is the argument so one value per root serves the whole call.
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;  // CHANGED: the listing is the argument
    /// Reads one file version with one fstat; returns the bytes shared and their stamp.
    fn read(&self, entry: &CorpusEntry) -> Result<FileVersion, CorpusError>;   // CHANGED
    /// Says whether a project may be read below the root, with the host's text when not (project.rs:413-418).
    fn root(&self) -> RootState;                                           // NEW: the eighth read
    /// Stats one path; Found (a regular file) carries a stamp, NotAFile and Missing (NotFound alone) do not.
    fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError>;      // main; CHANGED: NotAFile
    /// Answers a project lookup from the disk alone, memoised per value, allocating nothing on a hit.
    fn observe_entry(&self, path: SourcePath<'_>) -> ObservedEntryState;   // CHANGED: borrowed in, Copy out; memoised per value
    /// Lists every path observe_entry asked the disk about, for the kept store's proof.
    fn observed(&self, into: &mut Vec<EntryObservation>);                  // tip's Environment::observed
}
```

- `read` returns `FileVersion { bytes: FileBytes, stamp: Stamp }`, the bytes shared behind `FileBytes`'s private
  `Arc<[u8]>`. Main filled a caller buffer
  (`interface.rs:25`), which forces a copy into an owned buffer whenever bytes outlive the visit; the tip's whole run
  holds
  `Arc<[u8]>` (`check_session.rs:744`, `:789`) and keeps it past the visit for a pending closed reader. Given files are
  `CorpusFile { bytes: FileBytes }` and are handed out by `FileBytes` clones of one buffer, as `Source::provided` is
  today. The stamp is
  the read's one `fstat` on the open file (which `std::fs::read` already makes on the tip), so the store can keep it
  without a second stat; for a listed file it is the only stamp there is.
- `inventory` takes the listing (main fixed it in the factory). A walked entry carries the walk's `Stamp` (identity,
  size, write and change times, executable bit), which the walk already pays for (`entry.metadata()`). A listed entry is
  `CorpusEntry::Listed(path)` (5f), the caller's paths moved in with no copy and **no syscall**: the tip's run never
  stats
  a listed file before reading it (the SDK passes a listed corpus through untouched, `walk.rs:28`; a lone file is read
  with
  no stat, `check_session.rs:744`; the shard-weight stat only runs with more than one worker, `worker.rs:81`, `:117`),
  and
  main's `fn listed(` (one parallel stat per named file) would add one stat per listed file per request on the
  one-worker
  Tastemaker cell, undoing row 51. Absence comes from the read: `CorpusError::Missing { path, reason }`, told
  apart from `Unreadable`, where main folded "not found" into `Unreadable`; `reason` is the host's text, which the tip
  keeps
  (`ReadFailed { reason, missing }`) and prints in a refusal (`batch.rs:740`). So: a read file's absence (`saw`,
  `:217`), the executable stat (`host_columns.rs:15`, now `FileVersion.stamp.executable`) and the refusal's reopen
  (`batch.rs:740`) are answered by the read. A listed file no read reached is still asked of the disk, as on the tip:
  `is_absent`'s stat (`:209-210`) and `closed_workers.rs:33-34` (a path no source holds) count NotFound alone as absent,
  which is `stat`'s `PathStat::Missing`; a directory there answers `NotAFile`, present (ledger L50, spec.md decision
  11).
  The inode stat (`check_session.rs:782`) is a `stat` the caller makes only to group one path seen under two corpus
  values, and the shard-weight stat (`worker.rs:117`) a `stat` only when sharding (the size of `Found`, zero for any
  other answer, as `.map_or(0, ..)`), all as on the tip.
- `stat` is main's but for its found answer: `PathStat::Found(StampedEntry)` always carries a stamp (5f), so the kept
  store's validity check
  (`request_answers.rs:220`) asks the corpus instead of the disk.
- **One corpus value per root and given files, per call.** On the tip, every request of a call with the same authority
  and overlay shares one root id and one `Environment` (`entry.rs:439`), its listed paths are added to that root
  (`:471`),
  and the disk memo is one `Mutex` per environment (`project.rs:591`), cleared once per call (`entry.rs:375`). With the
  listing an argument, the corpus value is that root id: lint makes one per distinct (root, given files) per call and
  asks
  each request's `inventory(listing)` of it; its memo lives one call, which replaces the epoch counter. Made per
  request,
  the memo would be per request and a file version shared by several requests (row 50) would
  have no single observing authority (decision 6).
- `observe_entry` takes a `SourcePath<'_>` and returns the `ObservedEntryState`: the language's
  `FileProject::entry(&self, &Path) -> ObservedEntryState` calls it per lookup, and main's `&FilePath ->
  EntryObservation`
  made the bridge allocate a `FilePath(Box<str>)` and drop a cloned one on every memo hit, where the tip's hit allocates
  nothing (`BTreeMap<PathBuf, _>::get`, `project.rs:622`). The disk adapter makes one disk lookup per path for the
  life of the value, in a `Mutex`ed map the workers share (the tip's `Environment::physical`), and never answers from
  the files given beside the disk: the tip's collection and `read_file` call `physical` directly (`project.rs:224-226`,
  `:470-473`), so a given path absent from the disk is `Missing` there and enters the memo, while only
  `FileProject::entry` answers a given path `File` and a prefix of one `Directory` first (`project.rs:637-646`). That
  given-first answer is lint's walk bridge (spec.md decision 9; main's ignore adapter answered an exact given path
  first, which is not carried).
  `observed` lists the disk lookups, for the kept store's proof (the tip's `Environment::observed`, `project.rs:603`).
  The
  `Given` authority is the memory adapter (`GivenProjectInventory`'s completeness claim decides `Missing` against
  `Unknown`; its default, `Partial`, answers as the tip's `Authority::Given`), `Disk` is the ignore adapter. The
  memory adapter's `observed` lists every lookup it answered `Unknown`, so the kept store declines to keep, as the tip
  keeps no proof for a given environment (`stored.rs:1443`, test `:1590-1594`); for `Listed(paths)` it moves the paths
  in as `CorpusEntry::Listed`, for `Walked` it lists every given file (spec.md decision 12). `Scoped {
  roots }` is not the corpus's: the roots are a language request's search scope (`ryo_language::ProjectSearchScope`).
- `factory::ignore` and `factory::memory` return `impl CorpusPort` over the private `CorpusIgnoreAdapter` and
  `CorpusMemoryAdapter`; lint holds the port as `Box<dyn CorpusPort>` (form C: one call per root and per file), so a
  given
  request and a disk request share one holder type (main hid this behind `Arc<dyn CorpusPort>`, sdk
  `composition.rs:141`).
- The `impl FileProject for Environment` cannot move here: `FileProject` is outbound/language's trait and language must
  not depend on corpus. The bridges go to inbound/lint, privately, which imports both and holds the corpus value: the
  walk's bridge for `ScanFile.observe` (about 20 lines: a supplied path `File`, a prefix of one `Directory`, then
  `CorpusPort::observe_entry`, as `Environment::entry`) and the collection's bridge for `ProjectInputs.observe`
  (`observe_entry` alone, as `physical`); lint's listing declares the impl.
  The project sheet's decision 4 says "Environment and Authority to outbound/corpus"; this sheet takes their disk part
  and their memo, and hands the bridges to lint. No Option, for project's `ProjectInputs.observe` and execute's
  `ScanFile.observe`, both always given: every request has a corpus value (lint makes one per root and given files,
  with `disk_corpus` or `given_corpus`), so a bridge over it is the request's `FileProject` in every case. The tip's
  fallback when no `Environment` was built, the bare `Authority` (`project.rs:54-57`), is that same value: `Given` the
  memory adapter, `Disk` the ignore adapter; no memo-less `FileProject` is offered, and none is `Option`.
- `root` answers the project root check build 139 makes in `collect` (`project.rs:413-418`): `Usable` for a directory,
  `NotADirectory`, or `Unavailable` with the host's text; the memory adapter answers `Usable`, as the tip checks no
  root for `Authority::Given`. Lint calls it before the run and words build 139's two refusals into project's
  `ProjectInputs` (PM ruling R3); a listed inventory makes no syscall, so no other call can carry the host's text.

### 5c. Path globs

The path globs are lint's (5df): inbound/lint's sheet holds `PathGlobsPort` (`compile`, `parse`, `select`), `Glob`,
`GlobSchema` and `PathGlobsError`. Quoted for them, one per line:

```text
/// The SDK's error for a bad glob; it goes to lint with the path globs.
pub struct GlobSchemaError {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:22
impl TryFrom<&str> for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:40
/// A path glob whose text is private, made only through try_from; it goes to lint with the path globs.
pub struct Glob(pub(super) Box<str>);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:37
```

### 5d. How it is built

`factory::ignore(root, beside, skipped, I)` is main's (`factory.rs:9`) without the listing; `factory::memory(files,
inventory, I)` is main's, restored (`factory.rs:20`), with its files indexed by path (main scanned the list on every
`read`
and `stat`); both return `impl CorpusPort`, and a given file's stamp is made once, when the value is made (main hashed
the
bytes on every `inventory` and `stat`). Callers hold `Box<dyn CorpusPort>`. Only an edge calls a factory; the SDK and
the
command line hand inbound/lint a closure that makes the corpus.

### 5f. No Option (owner)

Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a
configuration ocnern like that" / "optional is moronic". The draft had two `Option`s in its public lines; each is now
a type that names its cases.

- **`CorpusEntry.stamp: Option<Stamp>`** meant two different entries: a path of a `Listed` inventory that nothing has
  looked at (`None`; no syscall, row 51), and an entry with a stamp from a walk, a `stat` or a given file (`Some`). It
  is now
  `enum CorpusEntry { Listed(FilePath), Stamped(StampedEntry) }` with `StampedEntry { path, stamp }`. `read` checks its
  one `fstat` against the entry's stamp only for `Stamped` (decision 5), which is now a match, not an `if let`.
  `PathStat::Found` carries `StampedEntry`, because a `stat` always has a stamp: the type now says what the prose said.
- **`Stamp.identity: Option<FileIdentity>`** was `None` only for a file given as text, which also had no real write or
  change time: main's memory adapter made one up by hashing the bytes into a date,
  `fn written(bytes: &FileBytes) -> Nanoseconds {` (memory/adapter.rs:81), and the tip's cache reads no stamp for a
  given
  file at all, it hashes its bytes, `let d = if let Some(v) = &source.provided {` (replay/stored.rs:790). So `Stamp` is
  now `{ origin: FileOrigin, size, executable }` with `enum FileOrigin { Disk { identity, modified, changed }, Given }`.
  `Stamp.size` and `Stamp.executable` read as before (the cache's key takes the mode from `Stamp.executable`); the
  identity
  that groups one path seen under two corpus values, and the two times the cache's trust rule reads
  (`pub fn older_than(self, second: i64) -> bool {` (request_answers.rs:51)), exist only under `FileOrigin::Disk`.
- No other `Option` is in a public line. `PathStat` (`Found`, `Missing`, `NotAFile`) and `RootState` (`Usable`,
  `NotADirectory`, `Unavailable`) name their cases.

Quoted in this section, one per line:

```text
/// Main's memory adapter making a write time up from the bytes; dropped, since a given file has no dates (FileOrigin::Given).
fn written(bytes: &FileBytes) -> Nanoseconds {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/memory/adapter.rs:81
let d = if let Some(v) = &source.provided {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:790
/// The cache's rule that both stamp times predate the run; it reads FileOrigin::Disk times, and stays the cache's.
pub fn older_than(self, second: i64) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:51
```

### 5e. What stops being public, and the counts

| Side | Public items in the concept | Stop being public / leave |
|---|---|---|
| main `f4ae3bd802` | 38 (11 + 6 + 21) | 19 named in api.txt's `# NO LONGER PUBLIC` (`FileBytes`, `GlobsMatcher`, `Matching`, `MatchCandidate`, `Hits`, `PlatformPath`, `NativeSeparator`, `with_separator`, `input_path`, `separator`, `FileNumber`, `SourceView`, `MatchingPort`, `answer`, the 3 matching methods with their 3 types, `Scenario`, `CASES`); `MatchingFake` is restored in lint as `PathGlobsFake` |
| tip `2a207464c` | 35 + about 14 in the executor | the executor's 14 (`versions`, `Version`, `ReadFailed`, `Source::is_absent`, three `SEEN_*`, `Authority` with `disk`/`with_roots`/`observe`, `Environment` with `new`/`observed`/`physical`, the store's `Stamp`, `host_columns::executable`) leave the executor; the SDK's `PathFilter` was never public |
| drafted | 73 public lines (api.txt) | |

`FileNumber` is named by nothing outside `values` at the tip (word grep); `SourceView` serves findings' line starts
(core's
`finish`, lint's `coordinates`), not files; both leave this concept.

Quoted in this section, one per line:

```text
if !matches!(request.corpus, Corpus::Walked) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/walk.rs:28
if count <= 1  @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:81
failed: Some(ReadFailed { reason: error.to_string(), missing: error.kind() == std::io::ErrorKind::NotFound }),  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:768
self.batch.schedule.listed(&root, physical, &p.0, &reader, &own).map_err(|refusal| execution(refusal.to_string()))?;  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:471
if let Some(&state) = memo.1.get(path) { return state; }  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:622
if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642
let state = if self.beside_paths.contains(path) {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:336
let files: Arc<dyn corpus::interface::CorpusPort> = match reading {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:141
/// Whether a glob set admits a path, an empty set admitting all; lint's select keeps that rule.
fn matches(&self, path: &str, empty_matches: bool) -> bool {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:77
impl std::fmt::Display for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:39
impl AsRef<str> for Glob {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:45
#[error("`{glob}` is not a glob: {reason}")]  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/schemas.rs:21
let read = std::io::Read::take(&file, before.size.0.saturating_add(1))  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:293
for group in by_path.values() {  @2a207464c:crates/ryo/crates/executor/src/check_session.rs:996
```

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-corpus`, `nu-hex-corpus`, `idiomatic-rust`;
tm-entries.md):
rows V13, V26, V41, V63, V64, V67 (corpus' part) and V75 FIXED.

- **Two corpus adapters** (V63): `CorpusIgnoreAdapter` and `CorpusMemoryAdapter`, pub(crate);
  `ryo_corpus::outbound::corpus::factory::ignore(..)` and
  `ryo_corpus::outbound::corpus::factory::memory(..)` return `impl CorpusPort`; no public adapter type. No flat factory
  (`factory-calls`, V67).
- **No bare text, integer or `Arc`** (V13; errors too, owner): `CorpusError` names the `FilePath` and an
  `InputReadFailure`;
  `FileIdentity { device: DeviceNumber, inode: InodeNumber }`; `CorpusFile.bytes` and `FileVersion.bytes` are
  `FileBytes`, which keeps the
  tip's sharing behind a private field (perf row 50) and lends `bytes() -> ByteSlice`.

**Files (full paths, so the stub layout places each type where named; stubs-specs.tsv).**

- `src/lib.rs`: `pub mod outbound; #[cfg(test)] mod cases;` and the flat re-exports of the types, the errors and
  `FileBytes`; `src/cases.rs` (the case harness). No `inbound` module.
- `src/outbound.rs`, `src/outbound/corpus.rs` (`pub mod interface; pub mod types; pub mod errors; pub mod factory; pub
  mod adapters; #[cfg(any(test, feature = "fixtures"))] pub mod fixtures;`) + `interface`:
  `src/outbound/corpus/interface.rs` (`CorpusPort`), `src/outbound/corpus/fixtures.rs` (`pub mod contract; pub mod
  fake;`), `src/outbound/corpus/fixtures/contract.rs` (`check`: the cases every implementer of the port runs),
  `src/outbound/corpus/types.rs` (`CorpusEntry`, `CorpusFile`, `CorpusInput`, `CorpusInventory`,
  `CorpusListing`, `ExecutablePermission`, `FileIdentity`, `DeviceNumber`, `InodeNumber`, `FileOrigin`, `FileSize`,
  `FileVersion`, `InputReadFailure`,
  `Nanoseconds`, `PathStat`, `RootState`, `SkippedDirectories`, `Stamp`, `StampedEntry`, and `CorpusPoint`, the crate's
  point type),
  behaviour value `corpus/types/file_bytes.rs` +
  `file_bytes/value.rs` + `file_bytes/value_test.rs` (`FileBytes`), `corpus/errors.rs` (`CorpusError`),
  `corpus/factory.rs` (`ignore`, `memory`),
  `corpus/adapters.rs`, `corpus/adapters/{ignore,memory}.rs`, `corpus/adapters/{ignore,memory}/adapter.rs` +
  `adapter_test.rs` + `constants.rs`,
  `corpus/adapters/ignore/types.rs` (`BytesRead`, `Stability`, the private `PlatformPath`, and what keeps adapter.rs
  under the 400-line `file-length` budget: `stamp_of`, a private function from `&std::fs::Metadata` to `Stamp`,
  never a public `From` impl on a listed type, and the `From` from the private `PlatformPath` into language's
  `FilePath`, which this listing does not carry),
  `corpus/adapters/ignore/fixtures.rs` + `fixtures/**` (test repositories), `corpus/fixtures.rs` (`pub mod fake;`),
  `corpus/fixtures/fake.rs` (`CorpusFake`) + `fake_test.rs`.
- `benches/performance.rs`, `benches/performance/corpus/bench.rs`; `tests/points.rs` (`corpus_enters_every_point`,
  `a_listed_inventory_enters_no_walk_point`), `tests/allocation.rs`
  (`inventory_and_read_allocations_per_file_do_not_grow_with_n`)

**Surface.** api.txt has three sections: 73 public lines (14 USE CASES: `CorpusPoint`; 53 PORTS: `CorpusPort`, its
contract
and the values it reaches; 6 FACTORIES). The adapters are private and the factories return `impl CorpusPort`; the fake
stays behind `fixtures`. `FileBytes::bytes` stays public: lint reads the bytes a read answers.

### 5T2. Tastemaker on the stubs

The Files paragraph names full paths, so the stub layout places each type in the file named. Nothing of the path globs
is
here (5df).

### 5df. Data flow

Owner: "we need to prove the data flow before we commit." `checks/dataflow.py` (the interface DAG) and the composition
probe (`idiomatic-sh-ryo-probe`, cold `cargo check -D warnings`) found what this section changes. Build 139's mechanisms
are moved, not redesigned.

- **The path globs leave for lint** (dataflow.md D19; the Tastemaker finding `plugin-schemas`:
  `src/outbound/path_globs/schemas.rs`
  stood at no port of this crate once `PathGlobsPort` moved to lint). The schema alone cannot move:
  `TryFrom<GlobSchema> for Glob` sits with `Glob`, whose field is private, and `Glob` with the calls that compile it,
  which this crate cannot keep without naming lint (a cycle). So `PathGlobsUseCase` (and its `Box<P>` forwarding),
  `Glob`, `GlobSchema`, `GlobRefusal`, `PathGlobs`, `ListedNumber`, `PathGlobsError`, `factory::globset()`, the globs
  fake and contract go to lint's `src/outbound/path_globs/` (api.txt, NO LONGER PUBLIC, one line each; moves.tsv and
  tests.tsv rows moved to lint's work order; decision 2's one implementation and decision 4's globs fake hold there).
  `globset` leaves this crate's dependencies. This crate keeps the files: the corpus port, its two adapters, fake and
  contract.

## 6. Proof it brings

| Proof | Source | Fate |
|---|---|---|
| the port contract, 5 rows | `fixtures/contract.rs` (both revisions) | **carried**, run by both adapters; restated where `read` returns `FileVersion` and `Missing` is its own answer |
| ignore adapter, 17 rows (`succeeds`, `refuses`) | `adapters/ignore/adapter_test.rs` (both) | **restated**: the listing row lists every named path with no stat (`a_listing_lists_every_named_file_without_a_stat_and_the_given_ones`), the four stability rows compare the entry's stamp with the read's one `fstat`, `a_file_that_is_not_there_is_refused_naming_its_path_once` answers `CorpusError::Missing`; the fixtures are rebuilt over the new shapes (moves.tsv rows 30, 31) |
| memory adapter, 11 rows | `adapters/memory/adapter_test.rs` (main only) | **restored from main** |
| corpus fake, 2 tests | `fixtures/fake_test.rs` (main only) | **restored from main** (the unstable-read test is the only test of `Unstable`) |
| globs contract, 3 rows; globset adapter, 2 tests | `execution/.../matching/fixtures/contract.rs`, `adapter_test.rs` | **carried**, restated against `PathGlobsUseCase` |
| matching fake, 1 test | `execution/.../matching/fixtures/fake_test.rs` (main only) | **restored from main** as `PathGlobsFake` (decision 4) |
| a listed inventory makes no syscall; a listed file's stamp and absence come from its read | none | **NEW** (tests.tsv `a_listed_inventory_makes_no_syscall`): a row of the ignore adapter's tests, counted by its `#[cfg(test)]` disk-call counter field (row 51) I3: was "a counting row in the port contract", which cannot read an adapter's counter |
| a path given beside the disk is looked up on the disk by the disk adapter | tip `project_test.rs` (read: no test calls `Authority::observe`, section 11) | **NEW** ignore adapter row `a_path_given_beside_the_disk_is_looked_up_on_the_disk` (decision 9); the given-first answer is tested with lint's bridge |
| `stat` tells a directory from nothing; `root` answers with the host's text | none | **NEW** ignore adapter rows `a_directory_stats_as_not_a_file_and_nothing_as_missing`, `the_root_answers_usable_not_a_directory_or_unavailable_with_the_hosts_text` (decisions 11, 10) |
| the memory adapter's `observed` and `Listed` inventory | none | **NEW** memory adapter rows `the_memory_corpus_lists_its_unknown_lookups_and_a_usable_root`, `a_listed_memory_inventory_moves_the_paths_in` (decision 12) |
| `walk_test.rs`, 1 (store directory skipped) | sdk (tip) | stays with the SDK (the skip is the edge's composition) |
| `select` equals a plain scan for literal, prefixed and other sets | none | lint's  |
| a listed file read once per identity; nothing stats a listed file again | none | **NEW**, split by owner I3: this crate's half is `a_path_has_one_identity_under_two_corpus_values` (ignore adapter tests: one `FileOrigin::Disk { identity }` from `stat`, a walk and `read`; no stat of a listed file before its read); the read-once count is the grouping's, application/execute's (the contract review, Needs other crates) |
| `observe_entry` asks the disk once per path; `observed` lists exactly those | none | **NEW** (`the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`, ignore adapter tests, its disk-call counter) I3 |

Mutation table for the new behaviour: answer `Missing` as `Unreadable` (caught by the restated not-there row); stat in
`observe_entry` on every call (caught by the counting row); drop the prefix bound in `select` (caught by the
scan-equality
table); hand out a copy instead of the given `Arc` (caught by an `Arc::ptr_eq` row on a given file).

## 7. Perf gains it carries

| Row | What | State | What in this draft keeps it |
|---|---|---|---|
| 50 | file versions shared by inode and content (Ryo workspace: 38,645 shared versions; 23,076,649 duplicate source bytes avoided; `build/tm-int/ONE-PATH.md:129`) | live | one corpus value per (root, given files) per call, so requests over one root share it, as they share the tip's root id; the caller reads each (value, path) once, and for one path seen under several values `stat`s each and calls `read` once per `Stamp.identity`, as the tip does (`check_session.rs:782`); `FileVersion.bytes` is an `Arc` shared by every slot. The content half (equal bytes under two identities, keyed with the permission and the project environment, `check_session.rs:799`) stays in execute, comparing `FileVersion.bytes`; it needs no new call |
| 51 | a listed file's absence known from the read made of it (stat-family calls on the Tastemaker check 119,444 -> 57,985; +2.0% CPU removed; `engine/STATE.md:11167`, `:11175`) | live | a listed inventory makes no syscall and a read file's absence comes from `read` (`CorpusError::Missing`), exactly the tip's mechanism; `host_columns.rs:15` and `batch.rs:740` are answered by the read, and a listed file no read reached is one `stat` (`is_absent`, `closed_workers.rs:33-34`, absent on `PathStat::Missing` alone), as on the tip, so the draft makes at most the tip's stats. The check: stat-family syscalls on the Tastemaker check at or below 57,985, on one worker and on many |
| 4 | a project environment only for files whose language uses the project (`perf-gains.tsv` row 4) | live | `CorpusPort::observe_entry`  is asked only by a `FileProject` lookup and memoised per path for the value's life; the corpus builds nothing per file, so a file whose language uses no project costs it nothing (the bridge and its "no `FileProject`" choice are execute's and lint's) F1: was in the work order's PERF only |
| 10 | keys only when the cache keeps (`perf-gains.tsv` row 10) | live | a read makes no content hash (decision 3); a file's identity is `Stamp.origin`'s `FileOrigin::Disk { identity }`, the one type the cache keys with (it was `Stamp.identity` before the no-Option pass) F1: was prose below the table only |
| 55 (added to perf-gains.tsv by its review) | literal include lists probe the sorted listing (52,833 probes replace 9,416,109 inventory visits; rule checks and path selection 1.879 -> 0.976 CPU-s; `engine/STATE.md:6746`), and prefix ranges where cheaper by count (2,917,414 matcher visits avoided on Ryo; `engine/STATE.md:7130`) | live, in the SDK | `PathGlobsUseCase::select` over a sorted `&[FilePath]`, with `PathGlobs` concrete; **a finding for the perf-gain inventory: a landed gain with no row**  held in lint now, with the path globs (lint sheet 7, section 5df) |

Gains this crate makes room for: row 10 (whole-call keys) depends on "a request's key computed once per rule text from
one
place (the corpus's file identity ...)": the identity is `Stamp.identity`, one type, which the cache sheet uses instead
of
its own `Stamp`. Row 2's kept store and row 14's warm store read file stamps; they read them from `PathStat` and
`FileVersion`.

**Would have landed inside this crate alone under the draft:** row 51 (all of it), row 50's inode half. **Would still
cross:**
row 50's content half (execute), row 10's keying (cache and lint). The literal probe and the prefix
ranges (row 55) are lint's.

**A risk the draft must not carry in:** main's ignore adapter reads with an `fstat` before and after
(`let before = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;` (ignore/adapter.rs:285),
`let after = stamp(&file).map_err(|error| unreadable_file(entry, &error))?;` (ignore/adapter.rs:296)), where the tip's
`std::fs::read`
makes one. Taken verbatim it adds a stat per file and undoes part of row 51. The adapter makes one `fstat` and checks
it against the bytes read (it reads one byte past the size, `adapter.rs:293`) and against the entry's stamp when the
entry
has one (walked or `stat`ed); the syscall count above is the gate. The same risk, larger, was in the first draft's
listed
inventory (main's `fn listed(`, a stat per listed file per request): withdrawn by the adversarial review.

**Room this crate keeps for itself (aim 3).** Both the tip and the draft read into a `Vec` and copy it into
`Arc<[u8]>` (`check_session.rs:744`); reading straight into an `Arc<[u8]>` sized from the `fstat` saves one copy per
file,
and a sharded memo for `observe_entry` in place of the one `Mutex` would cut lock contention between workers. Both would
land inside corpus alone; neither is drafted or measured.

Quoted in this section, one per line:

```text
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

```text
/// The bench that lists and reads every file of a tree; restated over FileVersion, with main's Memory variant back.
fn inventory_and_read(bencher: divan::Bencher<'_, '_>, variant: Variant) {  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:57
let inventory = adapter.inventory().expect("the tree is listed");  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:69
adapter.read(entry, &mut buffer).expect("the file is read");  @2a207464c:crates/ryo/crates/core/benches/performance/corpus/bench.rs:77
corpus: sdk::Corpus::Listed(request.files.into_iter().map(sdk::RelativePath).collect()),  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:128
```

## 9. Checks

IMPORTS: language, measure
The crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments`
(spec.md section 9; PATTERN.md section 9).
CROSSED: per file

- **Imports.** `measure`, the injected kit, and `language`, for `FilePath`, `RootPath`, `EntryObservation`,
  `ObservedEntryState` and
  `GivenProjectInventory` (main's corpus already imports them from `ryo_language`). outbound/language's drafted
  `IMPORTS: table, symbols, relations, operators, store` does not name corpus, so there is no cycle. This is an
  outbound -> outbound import: the plan's first draft and `checks/check-graph.py` allow it; the plan's section 4 and the
  common
  brief (8.1) say "outbound and languages import domain" only. Review B10 asks the owner to ratify "same-layer imports
  allowed when acyclic"; the owner accepted it (decision 1).
- **No layout word, no I/O type** in a signature (`std::fs::Metadata`, `std::io::Error` stay inside the adapters; errors
  are
  text). `std::sync::Arc<[u8]>` in `FileVersion` and `CorpusFile` is a sharing decision the whole run already makes, not
  a
  table layout.
- **How often it is crossed.** A corpus value: once per distinct (root, given files) per call. `inventory`: once per
  request (Walked or Listed; a listed one makes no syscall). `read`: once per file version, inside the worker that scans
  it
  (as the tip reads inside `visit`, `check_session.rs:996`). `stat`: per path the store checks on a warm run, and per
  member
  when one path is seen under several values or files are sharded, and per listed file no read reached. `root`: once per
  request whose rules read the project. `observe_entry`: per project lookup, memoised, no allocation, through two `dyn`
  calls (the language's `&dyn FileProject`, then lint's `Box<dyn CorpusPort>`) where the tip makes one; the
  `corpus.observe_entry` landing-gate line holds it. Never per row or per cell. Held as `Box<dyn CorpusPort>`: one
  `dyn` call per root and per file.
- **Enforcement.** Cargo: only an edge depends on `ryo_corpus`'s factories; the executor and lint lose `std::fs` reads
  of
  source files, held by nu-hex's `idiomatic.arch/io-at-boundary` (tm-entries.md section 5.14: no file system outside
  `**/adapters/**`)
  and the work order's `git grep`.
  Proposed entries: `crate-corpus`, `nu-hex-corpus`.

## 10. Decisions for the owner              (each: the example from the code; why; what we get; my recommendation)

1. **Where the file words live, and whether outbound may import outbound (review B10).** Example: `CorpusPort::stat`
   takes `&FilePath`, which is `ryo_language`'s (main imports it at `interface.rs` line 5), and the language sheet keeps
   `FilePath`, `RootPath`, `EntryObservation`, `ObservedEntryState` as its own. Why: the plan's first draft and the
   graph check let
   outbound import outbound; plan 4 and 8.1 do not. (A) corpus imports language, as main does (drafted; the bridge
   `impl FileProject` goes to lint). (B) the five words move down to domain/relations (which already owns `FileId`
   and the
   `filesystem_*` relations) and both outbound crates import domain only. What we get: (A) no change to two sheets; (B)
   the
   stricter rule holds. **Recommend (the review's B10 first option): ratify "same-layer imports allowed when acyclic",
   write it into the directions of `checks/check-graph.py`, and take A as drafted.** If the owner removes the edge
   instead, B, which needs the relations sheet to take the five words. (The first draft picked B; it changed to follow
   B10.) Accepted: `corpus` imports `language`: one outbound crate may import another when there is no loop, written
   into the plan.
2. **One path-glob implementation, with `select`.** Example: the SDK compiles path globs with its own `globset`
   (`PathFilter::compile`, `call_cache.rs:19`) while `MatchingPort::compile` has no caller and makes every path a
   `dyn Matching` call. Why: two implementations of one concept, and the fast one is private to the SDK. What we get:
   one
   `PathGlobsUseCase` with the literal probe and the prefix ranges, the SDK free of `globset`, `MatchingPort`,
   `GlobsMatcher`, `Matching`, `Hits` gone. **My pick: yes**, with the scan-equality case table first.
   Accepted: one path-glob implementation, the SDK's fast one, with `select` added, the scan-equality tests first.
3. **No content key in `FileVersion`.** Example: the plan's first draft's `FileVersion { bytes, stamp, content: Key }`;
   the store hashes
   with blake3 (`request_answers.rs:265`) and row 10 measured per-request hashing at +600 M instructions, unjustified.
   Why:
   a key computed on every read is paid by runs that keep nothing. (A) no key: the corpus gives identity and bytes, the
   cache hashes what it keeps (drafted). (B) the corpus computes the key on every read. **My pick: A.**
   Accepted: a read computes no content hash: the corpus gives identity and bytes, the cache hashes only what it keeps.
4. **Restore the memory adapter and the corpus fake.** Example: `pub fn memory(` (corpus/factory.rs:20) and
   `pub struct CorpusFake {` (fixtures/fake.rs:14), deleted in `f2d1845a4f` and `35b6eaf0cf`
   because nothing called them. Why: your rule that a designed contract is not dropped for having no caller; and the
   tip's `Corpus::Given` and `Authority::Given` re-implement it inside the executor (`Source::provided`,
   `Authority::observe`'s
   `None` arm). What we get: `Given` requests and Tastemaker's `Corpus::Given` go through the port; 4 tests (11 case
   rows and the
   unstable-read test) and a bench variant back. **My pick: restore.** The same rule covers main's `MatchingFake`,
   which the first draft dropped because "the globs have one implementation": restored as
   `fixtures::fake::PathGlobsFake`
   with its one test.
   Accepted: the memory adapter, the corpus fake and the globs fake are restored.
5. **A read checks stability with one `fstat`.** Example: main stamps before and after every read
   (`adapter.rs:285`, `:296`) and reads an unstable file twice; the tip does neither. Why: correctness (a file rewritten
   mid-read is not any version of it) against a syscall per file (row 51's measure). A listed file has no inventory
   stamp (section 5b), so the one `fstat` is checked against the bytes read (one byte past the size, `adapter.rs:293`:
   catches a file that grew or shrank) and against the entry's stamp only when there is one (walked or `stat`ed: also
   catches a same-size rewrite). (A) that (drafted); (B) main's before-and-after pair, one more `fstat` per file, which
   also
   catches a same-size rewrite of a listed file. **My pick: A**; B undoes part of row 51.
   Accepted: one `fstat` per read.
6. **One corpus value per root and given files, per call; the listing an argument of `inventory`.** Example: the tip
   gives every request of one call over the same root and overlay one root id and one `Environment`
   (`let root = if let Some(id) = self.versions.get(&*key).cloned() {` (session/entry.rs:439)), with one disk memo
   (`pub observations: std::sync::Mutex<(usize, BTreeMap<std::path::PathBuf, l::ObservedEntryState>)>,`
   (check_session/project.rs:591))
   cleared once per call (`let _ = self.observation_epoch.fetch_add(1, Ordering::Relaxed);` (session/entry.rs:375)); the
   Tastemaker check sends many listed requests per round (`corpus: Corpus::Listed(corpus.to_vec()),`
   (check/use_case.rs:584)).
   Why: main's `factory::ignore(root, listing, ..)` ties the listing to the value, and lint (review B7) makes one value
   per
   request, so the memo and the read sharing would be per request. (A) `inventory(&self, CorpusListing)` and one value
   per
   (root, given files) per call (drafted; lint's factory and step 1 change, the adversarial review "Needs other sheets"
   1).
   (B) keep main's signature and one value per request: more disk lookups per round, and a shared file version observed
   by whichever request's value reaches it first. **My pick: A.**

Quoted in this section, one per line:

```text
/// Main's factory for files given as text; restored, so given requests go through the port.
pub fn memory(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/factory.rs:20
/// Main's fake corpus, holding the only test of Unstable; restored behind fixtures.
pub struct CorpusFake {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/fixtures/fake.rs:14
let root = if let Some(id) = self.versions.get(&*key).cloned() {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:439
pub observations: std::sync::Mutex<(usize, BTreeMap<std::path::PathBuf, l::ObservedEntryState>)>,  @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:591
let _ = self.observation_epoch.fetch_add(1, Ordering::Relaxed);  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:375
corpus: Corpus::Listed(corpus.to_vec()),  @2a207464c:crates/tastemaker/crates/core/src/inbound/use_cases/check/use_case.rs:584
```

   Accepted: one corpus value per root per call, the listing passed to `inventory`.

7. **One use case with five calls, or five use cases?** Example: `CorpusUseCase { inventory, read, stat,
   observe_entry, observed }`; REVIEW-CHECKLIST A2 says one method per use case, and Tastemaker `use-case-methods`
   admits
   several only for a use case with its `fixtures/contract.rs` beside it (here:
   `src/outbound/corpus/fixtures/contract.rs`, beside the port).
   Why: `observe_entry` and `observed` share one memo, and every call shares the value made once per root per call
   (decision 6,
   build 139's `Environment`, M35); five use cases would be five values or one value behind five traits. (A) one
   contract use
   case with its contract beside it (drafted). (B) five one-method use cases built by one factory each over a shared
   inner value.
   **My pick: A**: it moves build 139's one authority as it is; B adds four traits and a sharing scheme no caller asks
   for.
   Outbound/cache (three calls) is in the same shape.
   Accepted: one use case `CorpusUseCase` keeps its five calls, with its contract beside it; checklist A2 allows several
   methods per use case. With pick 5's fix applied to corpus, the one use case is the one port
   `ryo_corpus::outbound::corpus::interface::CorpusPort`, its calls and its contract beside it; lint holds it directly.
   `root` (decision 10) is a sixth call on the same port.
8. **Which platforms the disk adapter builds for.** Example: `#[cfg(not(unix))] fn changed(_meta: &std::fs::Metadata)`
   (ignore/adapter.rs:227-230) and `#[cfg(not(unix))] fn executable(` (:368-371), while build 139's executor reads
   `use std::os::unix::fs::MetadataExt;` (check_session.rs:735) with no cfg, so build 139 builds on unix only, and
   `FileIdentity` needs `dev()` and `ino()`. (A) unix only: the unix arms stay, the `not(unix)` arms go (drafted). (B)
   keep both arms and invent an identity off unix. **Made: A**, a reading of the code; no answer changes.
9. **Whether the disk adapter answers a given path before the disk.** Example: `Some(env) if
   visit.authority.disk().is_some() && env.authority == visit.authority => {` (project.rs:225) asks `physical`, which
   checks no given file, for the collection and `read_file`; only `fn entry(&self, path: &Path)` (project.rs:637)
   answers a supplied path `File` and a prefix `Directory` first. (A) `observe_entry` asks the disk alone; lint's walk
   bridge adds the given-first answer, its collection bridge calls `observe_entry` alone (drafted). (B) one given-first
   `observe_entry` for both, which changes the collection's answers and `observed` whenever files are given beside the
   disk. **Made: A**, a reading of the code (B is a mechanism no one agreed).
10. **How lint checks the project root (PM ruling R3).** Example: `let entry = std::fs::metadata(root)`
    (project.rs:414) and the refusal with the host's text (:415). (A) a sixth call, `root`, answering `RootState`
    (`Usable`, `NotADirectory`, `Unavailable` with an `InputReadFailure`); the memory adapter answers `Usable`
    (drafted). (B) read the root through `stat` or `observe_entry`, which carry no host text and take a path below the
    root. **Made: A**, structure.
11. **How `stat` tells a non-file from nothing (ledger L50).** Example: `Ok(metadata.is_file().then(|| CorpusEntry {`
    (ignore/adapter.rs:150) folds a directory into `Missing`, while `.is_err_and(|error| error.kind() ==
    std::io::ErrorKind::NotFound),` (closed_workers.rs:34) counts NotFound alone. (A) `PathStat { Found, Missing,
    NotAFile }` (drafted). **Made: A**, structure; no answer changes.
12. **What the memory adapter lists and observes.** Example: main's memory `fn inventory(&self)`
    (memory/adapter.rs:88) lists every given file, and lint's `Corpus::Given` names no listing; the tip keeps no proof
    for a given environment, `let state = environment.authority.disk().and_then(|_| entry_kind(observed));`
    (stored.rs:1443). (A) `Walked` lists every given file, `Listed(paths)` moves the paths in, `observed` lists the
    `Unknown` answers (drafted). **Made: A**, a reading of the code.

## 11. Not checked

- **The syscall arithmetic.** With no stat in a listed inventory, the draft's stats are the tip's by construction
  (a read's `fstat`, a `stat` to group, to shard, or for a listed file no read reached), minus those the read answers
  (`host_columns.rs:15`, `batch.rs:740`); not measured.
- **How many project lookups** (`FileProject::entry`) dagster or the Tastemaker check makes: the allocation removed
  from `observe_entry` is argued per lookup, not counted.
- **The content half of row 50.** Whether execute's content grouping can key on `FileVersion.bytes` plus the permission
  and
  the environment exactly as `check_session.rs:799` does, without the corpus, is argued from the code, not tried. read
  `versions` (`@2a207464c:crates/ryo/crates/executor/src/check_session.rs:771` to :812): per alias group build 139 stats
  a disk file and reuses an earlier version of the same (device, inode, environment) without reading it, else reads it
  and keys (length, a given file's permission, the executable bit, the environment, the bytes). Everything this needs is
  a corpus value handed over: the entry's `Stamp` (`FileOrigin::Disk { identity }`, `executable`) before `read`, then
  `FileVersion.bytes`; the environment id is the project memo's (M35). So execute groups with no corpus call of its own,
  identity first and bytes only for a new identity, as build 139 does.
- **`select`'s exact contract.** Settled by `matches(path, empty_matches)` (`call_cache.rs:77-81`): the request's
  filter and the rule's include are both "empty admits all", so the request filter is one more `all_of` set; the call
  site
  at `entry.rs:630` was still not traced.
- **`Scoped { roots }`.** That the roots are the language request's search scope and not the corpus's is read from
  `Environment`'s `FileProject::roots` (now `FileProject::search_scope() -> &ProjectSearchScope`, the language
  listing's `Declared(roots) | Undeclared`; no Option), not from every caller of `Authority::with_roots`.
- **The epoch.** Read, not traced: the counter is bumped once per lint call (`entry.rs:375`) and environments are
  keyed per (authority, overlay, reader) (`entry.rs:439`), so a corpus value per (root, given files) per call matches it
  (decision 6); a walked corpus is still walked once per request (`inventory(Walked)`), as the tip's `walk.rs` does.
  traced: `epoch` bumps the shared `observation_epoch` once per call
  (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:375`), every `Environment` holds that
  counter (:430-435), and its physical-entry memo is dropped when the epoch has moved
  (`check_session/project.rs:604-620`); environments are kept per version id in `self.environments` (:439-444). So the
  memo lives one call per environment, which a corpus value per (root, given files) per call matches.
- **The orphan file** `C/adapters/memory.rs` at the tip (declared by nothing) and whether the tip's `memory/adapter.rs`
  is absent (it is absent from `ls-tree`; the module file is all that is left). `git ls-tree -r 2a207464c
  crates/ryo/crates/core/src/outbound/corpus` lists `adapters/memory.rs` and no `adapters/memory/` directory: the module
  file is the only thing left.
- **`project_test.rs`** and the project tests that exercise `Authority::observe`: not read.
  `check_session/project_test.rs` has 2 tests, both driving `collect` with `Authority::Given`
  (`@2a207464c:crates/ryo/crates/executor/src/check_session/project_test.rs:104`), carried in
  application/project/tests.tsv:71-72; no tip test calls `Authority::observe` (`git grep 'observe('` over `*_test.rs`
  and `tests/`: only the benchmark's own `observe`). The memo (mechanisms.md M35) has no test of its own at the tip.
- **Tastemaker:** which existing rule would hold "no `std::fs` read of a source file outside outbound": nu-hex's
  `io-at-boundary` (tm-entries.md section 5.14, every `src/**` path of a nu-hex crate outside `**/adapters/**`).
- **`SourceView`'s new home** is domain/tree's `PlaceBytes`, read by `Locate::place_of` (domain/tree api.txt:223): its
  only readers at the tip are `core/src/domain/finish/service.rs` and `core/src/inbound/use_cases/lint/coordinates.rs`
  (`git grep -lw SourceView 2a207464c`), both moved to domain/tree's `locate` concept. inbound/lint is a guess"
- **The perf-gain row** for the path selection (section 7): the figures are quoted from `engine/STATE.md` lines 6746 and
  7130 as written; their commits (`2fd0b6d686`, "Prune SDK glob selection with sorted inventory ranges", and the
  admission
  batch) were not matched figure by figure. matched: `engine/STATE.md:6744-6746` gives the literal-list probe on head
  d778bfa66 (claude/tm-live-admission): 52,833 probes for 9,416,109 inventory visits, rule checks and
  path selection 1.879 -> 0.976 CPU-s, the commit being 2fd0b6d686 ("Prune SDK glob selection with sorted inventory
  ranges", 13:14); `:7128-7132` gives the prefix ranges in the admission batch 7e93d8be1 (claude/tm-admission-small,
  17:07 UTC): 2,917,414 matcher visits avoided on Ryo, 124,841 on Root; all three commits are in 2a207464c, and section
  7's row 55 quotes those figures as written.
- **`ryo_matching`'s own tests** (5 tests, 2 scenario outlines): which rows are path globs and come here was not sorted.
  none is a path glob: `ryo_matching` serves RyoQL's matching (users at 2a207464c: the executor's
  `finish/plan_select.rs` and execution's globset matching port), and all its tests are in
  domain/operators/tests.tsv:157-161 (tests-coverage.tsv); the SDK's path filter uses `globset` directly
  (`@2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:6`).
- **Sheets written beside this one, read only for their lines on corpus.** inbound/lint now names
  `ryo_corpus::ExecutablePermission` and `ryo_corpus::PathGlobsUseCase` (lint api.txt:66, :168): settled. Settled
  since: edges/sdk names `ryo_corpus::{ExecutablePermission, Glob, GlobSchemaError}` (sdk api.txt:85, :87, :88), and
  outbound/language lists a top-level `ryo_language::GivenProjectInventory` (language api.txt:178). Open, from the
  adversarial review (its "Needs other sheets"): lint's corpus factory and the place of its reads, execute's "content
  key",
  cache's 5e line on the digest and its api.txt:92, the sdk and cli closures, scheduler's `par_iter` note.
  outbound/cache reads `FileVersion { bytes, stamp }` and `Stamp.executable` as drafted
  here, and leaves the stamp-trust rules (`older_than`: both times before the run's start) to "the corpus sheet". This
  sheet
  does not take them: `Stamp` is data, and whether a stamp may vouch for a later run is a keeping policy, the cache's.
  Not
  agreed between the two sheets.
- **`check-types.py`** (run after the adversarial review): 578 types, none defined twice, no name of this listing
  defined nowhere. `check-quotes.py`
  0 failures, `check-graph.py` 0 failures.

## Reconciled with the other crates

Applied to this crate from the other crates' "Needs other crates" lists; the lines above and the listing (api.txt) carry
each.

- tm-entries.md: `crate-corpus` drops "and path globs"; tm-entries.md section 5.15's corpus row is "present". perf-gains
  rows 10, 50, 51 name `CorpusPort::read` and `Stamp.origin`'s `FileOrigin::Disk { identity }`. execute's tests.tsv
  carries the counting test of build 139's `versions` grouping (item 3). benchmarks' sheet: `ignore(root, beside,
  skipped)`, `inventory(listing)`, `FileVersion.bytes: FileBytes`. mechanisms.md M35 aligned (the memo here, the
  `FileProject` bridge lint's). Section 5t's two module files list their mod lines as code. Decided: 14.8 and 15.7.

## The cache's layering fix applied to corpus (pick 5)

- **The problem.** Corpus is an outbound crate: its adapters read the disk. They implemented an inbound use-case trait,
  and lint
  declared a second trait with the same five calls only to forward to it. That is the cache's problem, which pick 5
  settled.
- **The fix, as the cache's.** Corpus declares one port, `ryo_corpus::outbound::corpus::interface::CorpusPort` (main's
  name and
  place), with its calls (`inventory`, `read`, `root`, `stat`, `observe_entry`, `observed`) and its contract
  `outbound::corpus::fixtures::contract::check` beside it. The factories `ignore` and `memory` return `impl CorpusPort`.
  USE
  CASES is empty; the lines it held are the port and the values it reaches, under PORTS.
- **Its callers hold it directly.** Lint's `disk_corpus` and `given_corpus` return `Box<dyn
  ryo_corpus::outbound::corpus::interface::CorpusPort>`
  (form C: `inventory` once per root, `read` once per file, `observe_entry` once per lookup, as before). The SDK's and
  the
  command line's closures box `ignore(..)` and `memory(..)` with no wrapper; the probe (`checks/dataflow_paths.py`) does
  the same.
  Lint's `CorpusPort`, its adapter and its `factory::corpus` are deleted; its recording fake moves to
  `src/inbound/use_cases/lint/fixtures/corpus.rs`, run against this crate's contract.
- **No mechanism changes.** No call, type or crossing moves; one `dyn` hop per call is removed (the forwarding adapter).

## Profiling (spec.md section 9; PATTERN.md section 9)

Takes the kit: `factory::ignore`, `factory::memory` (api.txt). Points: one `<Crate>Point` enum on the listing with
`From<..> for PointName`:

- `corpus.inventory` (`Inventory`)
- `corpus.inventory.walk` (`InventoryWalk`)
- `corpus.read` (`Read`)
- `corpus.root` (`Root`)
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

- `corpus.read` (per file version): +0.2% instructions or less against build 139 on fastapi and dagster, with
  InstrumentsOff; the stat-family syscall count (`strace -f -c`, row 51) unchanged.
- `corpus.observe_entry` (per project lookup): +0.2% instructions or less against build 139 on fastapi and dagster, with
  InstrumentsOff.
- `corpus.stat` (per path checked on a warm run): +0.2% instructions or less against build 139 on fastapi and dagster,
  with InstrumentsOff; the warm cells (P5) hold.
