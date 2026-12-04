# outbound/cache

The evidence for the cache's contract: what main (f4ae3bd802), the perf branch (2a207464c, build 139) and the parked
findings-only store K (ba657e79b) hold, what the draft keeps, and why. spec.md states the contract; this sheet carries
the quotes behind it. A full scope hit replays the cross-file rules (section 5b'); inbound/lint's kept-run adapter
`kept_run::factory::cached(C)` is the only caller of `read` and `keep`, and the product composes `memory` or `file` into
it (owner D4: one path); the scope key uses the corpus's observed entries, not a tree walk; the content digest is this
crate's, and corpus hands only `Stamp`; `running_build` is build 139's build-identity read (ledger L57).

Revisions: MAIN = f4ae3bd802 (release 0.2.0, live). TIP = 2a207464c (perf branch, build 139). K = ba657e79b (branch
`claude/kept-cache-findings-only`, the third side the brief names: the small kept store, parked; merge base with the
tip `043698327d`). Read only through `git -C /workspaces/idiomatic-public-benchmark show|grep|ls-tree|log`. Every
quote is one line followed by `@rev:path:line`.

F4: `CachePort::keeps`, `CacheKeeping` and the `keeps` point go: lint never asks whether the cache keeps; it calls the
kept-run adapter it is handed (`kept_run::factory::off()` or `cached(C)`) on every call, never a branch. `discard` is
the tests' null store. F4

## 1. Owns

What a run keeps for the next run: kept records under kept keys, read once and kept once per lint call.

One thing. It does not own what a record says (a file's findings, the rules that may be replayed: inbound/lint), how a
file is identified or whether it changed (its bytes, mode and stamp: outbound/corpus), or which programs are file-local
(domain/programs and domain/plan). On the tip and on K those are all in one place; the draft splits them (section 5).

## 2. On main (f4ae3bd802)

**Where.** `crates/ryo/crates/core/src/outbound/lint_store` (the `lint_store` port of `core`): 55 `.rs` files, 7,889
lines, 3,947 of them outside `_test.rs` files and `fixtures/`; three adapters (`postcard`, `memory`, `discard`) and a
test fake. The data its calls carry are in `ryo_values::domain::stores` (498 lines, 24 public items). Counted with
`git ls-tree -r` and `git show | wc -l` per file.

**The contract, verbatim** (doc comments omitted):

```text
/// Main's lint-store port; `CachePort` takes its place with two calls and bytes under keys.
pub trait LintStorePort: Send + Sync {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:27
/// Main's "does this store keep anything" call; not built (F4): lint's kept-run adapter decides instead.
fn keeps(&self) -> StoreKeeping;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:29
/// Main's read of the whole store; becomes `CachePort::read`, answering a `Kept` value.
fn stored(&self) -> Result<Arc<dyn ReadStore>, LintStoreError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:38
/// Main's handle over the old engine's kept tables and words; dropped, since no table or word is kept.
pub trait ReadStore: Send + Sync + std::fmt::Debug {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:42
/// Reads the kept tables; dropped with the old engine's store.
fn tables(&self) -> Stored;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:44
/// Reads the handed words; dropped, no word is kept.
fn handed(&self, wanted: &BucketsWanted) -> Result<ReadHanded, LintStoreError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:52
/// Reads old rows; dropped, no table is kept.
fn read_old(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:59
/// Starts an old-row batch; dropped with `OldRowBatch`.
fn begin_old_rows(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:71
/// Stages words for the next run; dropped, no word is kept.
fn stage_words(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:82
/// Reads staged words; dropped, no word is kept.
fn read_staged(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:92
/// Main's write of the whole store; becomes `CachePort::keep`, which writes nothing when unchanged.
fn keep(&self, stored: Stored, kept: &KeptRows) -> Result<(), LintStoreError>;  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:106
/// Main's old-row batch reader; dropped, no table is kept.
pub trait OldRowBatch: Send {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/interface.rs:13
/// The store's directory as a named string; kept unchanged.
pub struct CacheDirectory(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/types.rs:5
/// The build that wrote the store; kept, so another build's store reads empty.
pub struct BuildIdentity(pub Box<str>);  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/types.rs:9
/// Main's keeps-or-discards answer; not built (F4).
pub enum StoreKeeping {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/types.rs:13
/// Main's directory and build pair; renamed `CacheLocation`.
pub struct Store {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/types.rs:22
/// Main's store error; becomes `CacheError { Unreadable, Unwritable }`.
pub enum LintStoreError {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/errors.rs:5
NothingRead,  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/errors.rs:24
/// Main's postcard-table store factory; replaced by `file`, K's one-file form.
pub fn postcard(  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/factory.rs:8
/// Main's in-process store factory; kept as `memory`.
pub fn memory() -> impl crate::outbound::lint_store::interface::LintStorePort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/factory.rs:16
/// Main's null store factory; kept as `discard`.
pub fn discard() -> impl crate::outbound::lint_store::interface::LintStorePort {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/factory.rs:22
```

**Public items: 21** (3 traits, 10 trait methods, 4 types, 1 error, 3 factory functions), 26 with the 5 enum variants.
What it keeps: per run, the old engine's tables (`Stored`), the words each file handed the cross-file steps (`handed`,
read back by bucket), and staged fresh words; `keep` replaces the whole store atomically against the snapshot it read.

**Implementers.** `LintStorePostcardAdapter`, `LintStoreMemoryAdapter`, `LintStoreDiscardAdapter`, and the fake in
`fixtures/fake.rs`.

**Callers** (non-test files, by `git grep -l` on the port's names): core 12 (`application/file_analysis` 4,
`application/persisting` 1, `application/storing` 3, `inbound/use_cases/lint` 4), core benches 2, sdk 4, cli 4.
The edges pick the adapter:

```text
Some(store) => Arc::new(lint_store::factory::postcard(store)),  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:116
None => Arc::new(lint_store::factory::discard()),  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:117
let store: Arc<dyn LintStorePort> = Arc::new(lint_store::factory::postcard(kept_in));  @f4ae3bd802:crates/ryo/cli/src/resources/query/run/composition.rs:63
store: Arc<dyn LintStorePort>,  @f4ae3bd802:crates/ryo/crates/core/src/inbound/use_cases/lint/use_case.rs:125
Listed::Stored(self.store.stored().map(Some).map_err(StoringError::from))  @f4ae3bd802:crates/ryo/crates/core/src/application/storing/service.rs:129
```

and the SDK's public switch, which every host sets:

```text
/// The SDK's cache switch on main; the SDK's `cache::off()`, `cache::memory()` and `cache::at(path)` replace it (F5).
pub enum Cache {  @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:94
```

(`None`, `At(PathBuf)`). The build identity the edge hands in is the package name and version
(`cli/src/resources.rs:85-87`).

**Proof.** 14 `#[test]` over 63 case rows. The port's contract is one case table every adapter runs:

```text
/// Main's contract test over a fresh store; the draft's case table every store runs.
pub fn check(fresh: &dyn Fn() -> Box<dyn LintStorePort>) {  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:293
```

with ten cases:

```text
name: CaseName("a_store_nothing_was_kept_in_is_empty"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:56
name: CaseName("what_was_kept_is_what_is_read"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:62
name: CaseName("the_last_keep_stands"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:68
name: CaseName("a_file_no_language_could_parse_reads_back_with_what_was_said"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:74
"the_words_of_a_bucket_kept_as_they_were_stay_and_only_the_buckets_asked_are_read",  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:81
name: CaseName("the_words_of_a_file_used_again_move_to_its_number_now"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:88
name: CaseName("a_keep_that_must_copy_words_from_a_store_that_holds_none_is_refused"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:94
name: CaseName("a_run_keeps_against_the_store_it_read_whatever_another_run_kept_after"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:100
name: CaseName("words_staged_during_a_run_read_back_as_they_were_given"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:106
name: CaseName("an_old_row_read_in_a_batch_is_the_row_read_alone"),  @f4ae3bd802:crates/ryo/crates/core/src/outbound/lint_store/fixtures/contract.rs:112
```

The other 11 tests are the postcard adapter's own (`adapter_test.rs` and nine `schemas_test.rs`). End to end through the
SDK: two command-line replay tests use `Cache::At`
(`public_sdk_cache_tracks_given_source_edits_deletion_and_filters`,
`a_kept_walk_finds_what_a_whole_walk_finds_after_each_
edit`, `cli/tests/replay/filesystem.rs:54, 150`; the file's third test, `:20`, does not), and
Tastemaker's check has one case on the store:

```text
name: CaseName("the_lint_store_holds_every_file_read_and_one_edit_keeps_the_rest"),  @f4ae3bd802:crates/tastemaker/cli/src/resources/workspace/check/command_test.rs:54
```

No acceptance scenario names the store (core's `lint/acceptance.feature` has two outlines, neither about keeping).
A divan bench of the three adapters:

```text
use ryo_core::outbound::lint_store::factory::{discard, memory, postcard};  @f4ae3bd802:crates/ryo/crates/core/benches/performance/lint_store/bench.rs:11
```

**Tastemaker entries.** No `crate-` or `nu-hex-` entry (the port is a module of `core`). The SDK spec lists the public
switch, and two shared rules of the Rust spec apply to any cache:

```text
{ path = "ryo::linter::Cache" },  @f4ae3bd802:crates/ryo/tastemaker.toml:137
{ rule = "idiomatic.arch/one-cache-one-engine@0.1.0", include = ["**/*.rs"],  @f4ae3bd802:tastemaker/specs/idiomatic-rust/0.1.17/spec.toml:97
{ rule = "idiomatic.arch/digest-not-stamp-alone@0.1.0", include = ["**/*.rs"],  @f4ae3bd802:tastemaker/specs/idiomatic-rust/0.1.17/spec.toml:108
```

## 3. On the perf branch (2a207464c)

**Where.** No port. The proof of concept's own store: `executor/src/check_session/replay/stored.rs` (1,665 lines),
`stored/request_answers.rs` (653), `stored/shards.rs` (425), `check_session/stored_block.rs` (206): 2,949 lines
including 7 inline tests. Core's port was deleted  (`f2d1845a4f`: "the lint store port is deleted (Cache::At
opens the executor's own store, check_session/replay/stored; nothing opened core's)"; 72 files, 8,507 lines removed).

**What is public** (160 `pub` declarations in the four files, about 200 public fields). The centre:

```text
/// The tip's 32-byte key; `KeptKey` (16 bytes from `KeyWriter`) replaces it.
pub type Key = [u8; 32];  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:16
/// The tip's key maker over any `Hash`; `KeyWriter` replaces it with length-prefixed fields.
pub fn key(value: impl Hash) -> Key {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:35
/// The tip's whole-session store (53 public fields); dropped, decision 1.
pub struct Store {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:367
/// Opens the whole-session store; dropped with it.
pub fn open(root: &Path, readers: &[impl session::source::Source]) -> Res<Self> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:442
/// Opens it at a directory; dropped with it.
pub fn directory(dir: PathBuf, readers: &[impl session::source::Source]) -> Res<Self> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:445
/// Writes the whole-session store; dropped with it.
pub fn publish(&mut self) -> Res<usize> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:541
```

`Store` has **53** public fields (`stored.rs:368-420`; the plan's "about 55") and **33** public methods
(`stored.rs:442-1472`; the plan's "35"). Eleven take the driver's own types and cannot be separated from it as written:

```text
/// Saves one request's receipt; dropped with the whole-session store.
pub fn save(&mut self, id: Key, idx: usize, r: &super::Receipt<'_>) -> Option<Key> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:685
/// Records a refused request; dropped with the whole-session store.
pub fn decline(&mut self, id: Key, reason: &crate::check_session::refusal::Refusal) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:717
/// Binds a batch's plans; driver code, dropped with the store.
pub fn prepare(&mut self, b: &Batch) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:780
/// Probes a batch for kept answers; driver code, dropped with the store.
pub fn probe(&mut self, b: &Batch) -> (Vec<usize>, Vec<PriorClosed>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:865
/// Reuses closed answers; driver code, dropped with the store.
pub fn reuse_closed(&mut self, b: &mut Batch, candidates: Vec<PriorClosed>) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:919
/// Admits rows into the store; driver code, dropped with the store.
pub fn admit(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:982
/// Reads a file-local answer; driver code, dropped with the store.
pub fn local(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1238
/// Reads closed answers; driver code, dropped with the store.
pub fn closed(  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1371
/// Reuses a project context; driver code, dropped with the store.
pub fn reuse_context(&mut self, environment: Option<&project::Environment>, proof: Option<Proof>) -> bool {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1409
/// Remembers project entries; driver code, dropped with the store.
pub fn remember_entries(&mut self, environment: &project::Environment) {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1440
/// Proves a population is unchanged; driver code, dropped with the store.
pub fn population_proof(&mut self, p: &Population, root: &str) -> Option<Proof> {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1472
```

It keeps the whole session: per file version and binding a `Local` record (report, frontier block numbers, unavailable
relations), the frontier column blocks of the cross-file operators, per request a packed answer `Packet` and a `Record`
of proofs, file stamps, groups and notes. A kept answer is valid when the build key, the file's stamp and blake3
content hash, the file version key, the rule text key and the binding key match (`stored.rs:449-466, 786-821`;
`request_answers.rs:202-293`). The frontier blocks are restored into the driver's `World`:

```text
/// Encodes a frontier block; never kept (project decision 3).
pub fn encode(block: &Block, world: &World) -> Vec<u8> {  @2a207464c:crates/ryo/crates/executor/src/check_session/stored_block.rs:41
/// Restores a frontier block; never kept.
pub fn restore(bytes: BlockBytes, world: &mut World) -> Option<Rc<Block>> {  @2a207464c:crates/ryo/crates/executor/src/check_session/stored_block.rs:139
/// The tip's file stamp; goes to corpus, which hands it to lint.
pub struct Stamp {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:29
```

The build key is the executable's build id or the blake3 of the whole executable, combined with each reader's name and
identity (`stored.rs:446-458`), worked out inside the store.

**Callers.** executor 2 files (`replay/batch.rs`, where the driver calls `prepare`, `probe`, `local`, `reuse_closed`,
`admit`; `replay.rs`, the command line's replay), sdk 2 files (`session/entry.rs`, `session/call_cache.rs`):

```text
store.admit(self, &mut state.world, &mut state.answers, &mut state.contributions, &probe);  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/batch.rs:527
let mut store=root.map(|p|stored::Store::open(p, readers).expect("open request store"));  @2a207464c:crates/ryo/crates/executor/src/check_session/replay.rs:152
sdk::Cache::At(path) => Some(path.as_path()),  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:48
session.publish();  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:58
self.store=directory.map(|p|replay::stored::Store::directory(p.to_owned(), &self.languages))  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:297
let digest = replay::stored::key((&query, &parameters));  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/entry.rs:574
/// The SDK's whole-call memo on the tip; its key digests become `KeyWriter`, the memo is lint's.
pub(super) struct CallCache {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:117
/// Digests a query into a key; becomes `KeyWriter`.
pub(super) fn query(&mut self, query: &str) -> (Rc<str>, stored::Key) {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/session/call_cache.rs:216
```

The public switch is unchanged from main:

```text
/// The SDK's cache switch on the tip, with the session mode; the session mode is dropped (decision 1).
pub enum Cache {  @2a207464c:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:77
```

**Measured**: the store is 53 MB on fastapi (frontier blocks 48.9 MB of it), 290 MB on Django,
518 MB on dagster; with `Cache::At` the Tastemaker check costs +27% engine CPU, +60% wall cold and a 291 MB store
against the 2.48 MB bar; one edit on Django 1,542 ms against the 177 ms bar.

**Proof.** 7 inline tests in the store files:

```text
/// A whole-session store test; dropped with the store (decision 7).
fn mapped_replay_copies_untouched_rows_into_a_changed_file_record() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1519
/// A whole-session store test; dropped with the store.
fn contextual_proofs_recheck_absence_and_reject_unknown_entries() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1562
/// A whole-session store test; dropped with the store.
fn answers_replay_after_publish_with_each_requests_inputs() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1598
/// A whole-session store test; dropped with the store.
fn interleaved_requests_keep_their_own_effective_inputs() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:533
/// A whole-session store test; dropped with the store.
fn prior_leaf_proves_only_one_physical_change_in_the_same_scope() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:571
/// The old store's stamp test; dropped, since the small store keeps no stamp.
fn both_timestamps_must_precede_the_snapshot_tick() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:606
/// Kept rows keep nulls, -1 and multiplicity; restated in the contract case table.
fn restored_rows_preserve_nulls_negative_one_and_multiplicity() {  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored/request_answers.rs:624
```

and 7 SDK tests through `Linter::lint` with `Cache::At`:

```text
/// SDK end-to-end: cold, warm and edited runs answer alike; held by edges/sdk.
fn cold_warm_and_edited_runs_answer_as_a_cold_run_over_the_same_files() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:93
/// SDK end-to-end: a keep is on disk before lint returns; held by edges/sdk.
fn a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:109
/// SDK end-to-end: an unreadable file stays unread warm and cold; held by edges/sdk.
fn a_file_that_cannot_be_read_is_unread_cold_and_warm_over_a_kept_cache() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:124
/// SDK end-to-end: a deleted file has no finding next run; held by edges/sdk.
fn a_deleted_file_has_no_finding_in_the_next_run() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:145
/// SDK end-to-end: a refused run leaves the store as it was; held by edges/sdk.
fn a_refused_run_leaves_the_store_as_it_was() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:156
/// SDK end-to-end: a damaged store reads as none; held by edges/sdk and the contract.
fn a_damaged_store_answers_as_if_there_were_none() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:169
/// SDK end-to-end: syntax-gated rules answer alike cold and warm; held by edges/sdk.
fn a_rule_that_needs_accepted_syntax_answers_alike_cold_and_warm() {  @2a207464c:crates/ryo/crates/sdk/tests/lint_cache.rs:212
```

Main's command-line replay tests are still there (the two on the cache at `filesystem.rs:52, 143`). Tastemaker's
`the_lint_store_holds_every_file_read...` case is not (`git grep` at the tip: no hit).

**Tastemaker entries.** The same three: `{ path = "ryo::linter::Cache" },` (`crates/ryo/tastemaker.toml:127`) and the
two shared rules (`tastemaker/specs/idiomatic-rust/0.1.16/spec.toml:95, 106`). The tip's docs still describe core's
three adapters (`crates/ryo/docs/README.md:160`), which no longer exist.

**The third side, K (ba657e79b): the small store.** Two commits on `043698327d`: `e4cb337bc1` ("the kept cache is the
findings of each file (what the old image kept), the whole-session store only under bench-hooks") and `ba657e79b9`
("hashes each rule's query text and modules, not their debug text (warm 0.6 s to 0.02 s on fastapi)"). One file of the
SDK, 762 lines, one inline test:

```text
/// K's lint call over the kept store; lint's part, not this crate's.
pub(super) fn execute(  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:95
const SCOPES: usize = 8;  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:29
/// K's plan of what to replay; lint's part.
fn plan(request: &LintRequest, engine: &LinterLintEngine, directory: &Path, build: &Digest, store: &Store) -> Option<Plan> {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:328
let scope: Key = hasher.finalize().as_bytes()[..16].try_into().ok()?;  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:374
hasher.update(&metadata.permissions().mode().to_le_bytes());  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:392
/// K's check that project dependencies are unchanged; lint's part.
fn dependencies_current(root: &Path, dependencies: &[ProjectDependency]) -> bool {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:404
/// K's build identity from version, size and time; the edge makes it from the build id instead (decision 2).
fn build_identity() -> Digest {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:463
hasher.update(&metadata.len().to_le_bytes());  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:467
/// K's read of the findings file; the file adapter's `read`.
fn load(directory: &Path, build: &Digest) -> Option<Store> {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:640
/// K's atomic write of the findings file; the file adapter's `keep`.
fn publish(directory: &Path, build: &Digest, store: &Store) -> std::io::Result<()> {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:684
let not_file_local = super::session::take_not_file_local();  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:138
if !rest.is_empty() {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:122
Cache::At(directory) => super::kept::execute(directory, engine, requests, &mut |requests| {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/entry.rs:63
Session(PathBuf),  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/types.rs:86
```

How it works: a request over a listed corpus gets a scope key (blake3 of the build, each language's name and build,
the request's other fields, each rule's id, query text and modules, the sorted file names, and the names and kinds of
the tree below the root); each file a key (scope, name, mode, content digest). The store keeps per scope the rules that
are not file-local, the project files the run observed (with a fingerprint, or "missing"), and per file key the file's
findings, unknowns, unread reason and skipped rules. A run replays the file-local rules' records, hands the executor
the file-local rules over the files with no record, and runs the other rules over every file every time (`kept.rs:122`).
One file `findings.bin` (checksum, magic, build, scopes), at most 8 scopes, written by temp file and rename once per
lint call. The whole-session store remains as `Cache::Session` under `bench-hooks`. Tests: K's `lint_cache.rs` has 10,
four of them new:

```text
/// K's test that the store holds findings and no session; held by edges/sdk.
fn the_store_holds_the_findings_and_no_session() {  @ba657e79b:crates/ryo/crates/sdk/tests/lint_cache.rs:214
/// K's test that cross-file findings are never replayed by file; held by edges/sdk.
fn a_finding_that_depends_on_another_files_content_is_never_replayed() {  @ba657e79b:crates/ryo/crates/sdk/tests/lint_cache.rs:228
/// K's test that a mixed request answers as cold after an edit; held by edges/sdk.
fn a_request_of_both_kinds_answers_as_a_cold_lint_after_an_edit() {  @ba657e79b:crates/ryo/crates/sdk/tests/lint_cache.rs:246
/// K's test that a rerun evaluates nothing and one edit one file; held by edges/sdk.
fn an_unchanged_rerun_evaluates_no_file_and_one_edit_evaluates_one() {  @ba657e79b:crates/ryo/crates/sdk/tests/lint_cache.rs:267
/// K's test that a record is current only while observed files are unchanged; held by inbound/lint.
fn a_record_is_current_only_while_the_files_the_project_read_observed_are_as_they_were() {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:736
```

(K branched before `22b59bd30e`, so it lacks the tip's unread-file test.) Measured (notes 20:39
; store, warm, one edit): fastapi 840 KB, 23 ms, 301 ms; Django 2.6 MB, 87 ms, 475 ms; pandas 2.7 MB, 51 ms,
389 ms; dagster 3.7 MB, 111 ms, 397 ms; TypeScript and Rust 11 to 117 KB, 5 to 20 ms, 40 to 57 ms; cold equal to plain
cold. Not file-local: 7 of 413 Ruff programs, 0 of 96 Oxlint, 0 of 70 Clippy. The TypeScript and Rust warm figures are
a session note, not gate cells: build 139's warm cells are hono 7.0, vite 14.0, ripgrep 4.9 and clap 5.6 ms
(gate-outcome.md), K is not measured on them, and spec.md section 11 holds them open.

## 4. What changed between them

- **Removed:** core's port, its three adapters, its 14 tests and its bench (`f2d1845a4f`). Nothing called it
  any more: since `f2869d1f74` the executor moved into the workspace) the SDK's `Cache::At` opened the executor's
  own store.
- **Added:** the executor's whole-session store, born as bench code  (`c38f9a272a`, "Retain typed file
  contributions and consumed closed answers across sessions") and grown by 57 commits; `964de529e7` moved
  Tastemaker's whole-session retained store into it (1,043 lines added to `stored.rs`): the bead's suspect for the 100x
  store; `b640148bed` added per-rule hashing and the file record bitset (perf row 10).
- **Changed:** what is kept. Main kept the old engine's tables and handed words; the tip keeps the whole session
  including frontier columns; K keeps findings per file. Main's edge passed the build as name and version; the tip
  reads the executable; K hashes the executable's size and modification time.
- **Lost that should not have been:** the port and its ten contract cases (the tip's store has no contract, only
  seven tests of its internals); the adapter bench; Tastemaker's store case. **Lost on the way, and right to lose:** the
  old image's per-file store (`crates/ryo/crates/engine/benches/vec/retained.rs`, 770 lines at `ab8b13b6cc`, deleted by
  `efe8dd97de` ), whose figures are the warm and one-edit bars; it replayed every program per file with no
  file-local guard (no such check in the file; the bead's 19:41 note). K restores it with the guard.
- **Stale on the tip:** the retention bench reads `.ryo_cache/findings.postcard`, which nothing writes (the tip writes
  `session.postcard`, K writes `findings.bin`):

```text
store = root / ".ryo_cache" / "findings.postcard"  @2a207464c:crates/ryo/benchmarks/retention/edit_matrix.py:121
let previous = fs::read(dir.join("session.postcard")).unwrap_or_default();  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:463
```

## 5. The drafted public interface

The listing is `api.txt` beside this sheet: 65 public lines (13 USE CASES: `CachePoint`; 46 PORTS; 6 FACTORIES), with
`[derives: ..]` tags on `Kept`, `KeptScope`, `KeptRecord`, `ScopeLookup`, `KeyWriter`, `RecordWriter`,
`RecordTruncated` and `CacheError`. This part explains each changed or new line.

**The claim it starts from** (the plan's first draft): `CachePort { keeps, answers(&AnswerKey) -> Option<KeptAnswers>,
keep(AnswerKey, &KeptAnswers) }`with `AnswerKey { Request(Key), File(Key) }`, keyed "from the corpus's file identity,
the rule text and the build". Checked against the code: (1) the small store's code exists (K), contrary to the
appendix's "NOT FOUND"; (2) K reads the whole store once and writes it once per lint call, and so did main
(`stored()` then `keep`); a per-key `keep` would write per file or need a hidden flush. So the draft keeps main's
two-step shape (read a snapshot, keep a snapshot) and K's content; (3) K needs no request-level key: a request is a
scope, a file is a key under it; (4) `KeptAnswers` would have to name lint's `Finding`, which outbound may not import
(the directions: outbound imports domain only). So records are bytes and the keys are the cache's.

### 5a. The port

The port is `ryo_cache::outbound::cache::interface::CachePort`, declared here. inbound/lint's kept-run adapter
`kept_run::factory::cached(C)` is its only caller of `read` and `keep`; the product composes `memory` or `file` into it;
`discard` is the tests' null store (decision 8, owner D4). There is no `keeps` (F4).

```text
/// The port every store implements; lint's `cached(C)` reads and keeps through it.
pub trait CachePort: Send + Sync {  @new
/// Answers the whole store; empty when nothing, another build's or a damaged store is there.
fn read(&self) -> Result<Kept, CacheError>;  @new
/// Writes the whole store atomically; nothing when unchanged.
fn keep(&self, kept: &Kept) -> Result<(), CacheError>;  @new
```

- `read` is main's `stored()` as a value instead of a second trait object (`Arc<dyn ReadStore>`), and K's `load`. An
  empty store, another build's, or a damaged one (bad checksum or magic) reads as an empty `Kept`, as K and the tip do
  (tip test `a_damaged_store_answers_as_if_there_were_none`); `Unreadable` is kept for a directory that exists and
  cannot be read.
- `keep` is main's `ReadStore::keep` and K's `publish`: the whole snapshot, atomic (a reader sees the old or the new),
  on disk before it returns (the tip's "a host may end its process without running destructors", `entry.rs:57-58`).
  Main's `NothingRead` goes: a keep writes the snapshot it is given, which already holds the scopes it read.
- A keep whose encoding's checksum equals the one on disk writes nothing: no temp file, no fsync, no rename. K's warm
  figures (section 3) are measured with this skip; without it every unchanged rerun pays two fsyncs:

```text
if std::fs::read(&path).ok().is_some_and(|previous| previous.split_at_checked(32).is_some_and(|(sum, _)| sum == checksum.as_bytes())) {  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:714
std::fs::File::open(directory)?.sync_all()  @ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:726
```

  The draft keeps K's way (decision 10): `keep` reads the file on disk and compares its first 32 bytes; `Kept` holds no
  checksum. So a keep after another run's keep writes, and the last keep stands (main's case
  `a_run_keeps_against_the_store_it_read_whatever_another_run_kept_after`).

- `impl<C: CachePort + ?Sized> CachePort for Box<C>` forwards both calls, so a `Box<dyn CachePort>` is a `CachePort`
  (the contract table runs every store through it; lint's `cached<C: CachePort + 'static>` takes it). The port is
  object safe (two `&self` calls, no generics).

### 5b. The snapshot

`Kept` is opaque (K's private `Store { scopes }`); `Kept::find(&KeptKey)` and `Kept::put(KeptKey, KeptScope)` are the
two things K does with it (`kept.rs:376-381` find, `:179-180` retain and push); `put` evicts nothing. Both adapters keep
only what the crate-visible `Kept::recent` yields, the last `SCOPES` (8) scopes, as K drains before it publishes
(`kept.rs:29, 184-186`; decision 12), so the limit is not in a signature. `Kept` derives Clone, Debug, Default,
PartialEq and Eq (ledger L45; decision 14).
`KeptScope { whole, files }`: `files` is K's `BTreeMap<Key, Answer>` with the answer as a record; `whole` is the
scope's own record: what K keeps per scope (`not_file_local`, `dependencies`) plus what K does not keep, the answers of
the rules that read across files as of the last run over these exact file keys (decision 3).
K's look-up is a search of the
most-recent list (`kept.rs:376-381`), and its two cases mean different work for lint, so `find` answers
`ScopeLookup::Found(&KeptScope)` (the last run kept this scope; lint re-observes its project files, then replays) or
`ScopeLookup::Missing` (a first run, another request, or evicted past the adapter's limit; lint runs the request whole
and puts the scope it makes).

### 5b'. A full scope hit replays the cross-file rules (part of the draft; review B6)

The first draft offered this as decision 3; the review makes it part of the draft, because without it the warm cell
regresses: dropping the whole-session store (decision 1) loses Django's 32 ms warm run at build 139, and K's
findings-only store gives 87 ms (section 3), since K runs the rules that are not file-local on every rerun
(`kept.rs:122`). What the draft holds: `KeptScope.whole` carries, besides K's `not_file_local` and `dependencies`, the
last answers of the cross-file rules over exactly this scope's file keys. Lint replays them, and does not enter the
cross-file phase at all, only when every file key of the scope hits and every observed project file is as it was
(application/project's decision 3: "no carried row crosses the cache; on a full scope hit the cross-file phase is not
entered"). Any miss runs the cross-file rules over every file, as K does. No port line changes: it is one record more
per scope, written and read by lint. Done when: a K-style test that an unchanged rerun evaluates no cross-file rule and
a
rerun after an edit of any one file runs them all again, and the warm cell measured (decision 6).

### 5c. Keys and records

`KeyWriter { new, field, key }` is the one way a `KeptKey` is made: K's `field` (length then bytes, `kept.rs:422-425`)
over blake3, cut to 16 bytes (`kept.rs:374`). Lint feeds it the scope's fields and, for a file, the scope key, the name,
the mode and the bytes the corpus hands it (the corpus draft's `FileVersion { bytes, stamp }`, with the mode in
`Stamp.executable`; K hashes the bytes first and feeds the digest, `kept.rs:393`, which costs the same).
ADV: K stats each listed file and then reads it (`kept.rs:386`); under the draft the mode is `Stamp.executable` from the
same read (perf row 51: no separate stat), it is the `ExecutablePermission` a rule can see, not K's full mode bits (a
chmod a rule cannot see no longer misses), and the `FileVersion` read for the key is the one the scan is handed (row 50:
read once). K's scope key also walks the whole tree below the root (`kept.rs:373`, `tree` at `:428`): lint may do no
I/O of its own and no corpus call lists a tree. The draft drops the walk: lint records in `whole` every entry the
corpus's `observed` reports (`CorpusPort::observed`, "for the kept store's proof") with its state, and a scope hits
only while each re-observes the same (`observe_entry`), as K's `dependencies` do for files read. That is cheaper than
K's walk on every rerun. If the project read ever enumerates a directory (a new sibling must miss), corpus needs a call
that proves a directory's population; listed under "Needs other sheets" in the adversarial review. The corpus draft
says the stamp's hashing "stays with outbound/cache" (its NO LONGER PUBLIC line for the tip's `Stamp`): the draft has no
stamp shortcut (K reads and hashes every listed file on every run: fastapi warm 23 ms). If one is wanted, it is a record
lint keeps in `whole` (path and stamp to the last digest), with the stamp deciding only whether to hash again
(`digest-not-stamp-alone`); no port line changes. Making the key here is what the programs sheet means by "the
digest is the cache's" (its NO LONGER PUBLIC lines for `Modules.digest`, `PrepareRequest.digests`, `rule_digest`).
`RecordWriter { new, number, bytes, record }` and `RecordReader { new, number, bytes }` are K's private `Writer` and
`Reader` (`kept.rs:479-565`): the one form a record is written in. A number is 8 bytes little-endian both ways and a
byte string is its length as a number, then its bytes (`kept.rs:482-488`, `:528-542`); K's one-byte tags (`byte`,
`push(1)`) are lint's and are written as numbers (decision 11). (no Option; was `-> Option<u64>` and
`-> Option<&'r [u8]>`): K's reader answers `None` only when the record ends before the field (`split_at_checked`), which
is a failed read, so `number` and `bytes` return `Result<_, RecordTruncated>`; lint's `?` carries it, and lint reads a
scope holding such a record as missing, as K's `load` reads a store it cannot decode as empty. What lint writes with
them (a finding's rule, slot,
place and columns: K's `write_answer`/`read_answer`, `kept.rs:568-638`) is lint's, because the finding is lint's type.
K's `text`, `slot`, `unreadable` and `rule` helpers are lint's; text is `bytes` read as UTF-8.

### 5d. How it is built

`file(CacheLocation, I)`, `memory(I)`, `discard(I)` are main's three factories (`postcard` renamed `file`: the form is
the adapter's). `CacheLocation { directory, build }` is main's `Store` renamed; `build` is `running_build()`, build
139's read moved here (ledger L57):

```text
let build = if let Ok(file) = object::File::parse(&image)  @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:449
```

Owner D4 names which store each caller passes; there is one path, and lint never branches on it. Where build 139 passes
`Cache::At(dir)` (Tastemaker's check, the warm and one-edit images) the SDK's `cache::at(path)` composes
`cached(file(CacheLocation { directory, build: running_build()? }, ..))` and returns the `Result` (L79); where it passes
`Cache::None` on a linter that can be called again (the SDK's `Linter`, Tastemaker's dry run, the image that replays the
check) the SDK's `cache::memory()` composes `cached(memory(..))`; a one-call process (`ryo query run`, the cold cells'
images) composes lint's keep-nothing `off()`, which makes no key and reads nothing. `discard` is the tests' null store.
lint's `cached<C: CachePort + 'static>(C)` holds the store generically and is held as `Arc<dyn KeptRunPort>`, crossed
once per lint call. The walk's skip of the store's own directory moves into the SDK's composition of `cache::at` (ledger
L45; main `cli/src/resources.rs:59-68`; the tip's `walk.rs:32`).

### 5e. Where each part of K and the tip goes

| Code today | Goes to |
|---|---|
| K `load`, `publish`, `Writer`, `Reader`, `field`, the file form, `SCOPES` (about 220 lines) | here |
| K `plan`, `remember`, `replay`, `execute`'s job split (about 400 lines) | inbound/lint |
| K `dependencies_current` (file reads), the stamp and content digest | the stamp is outbound/corpus's (`Stamp`); the content digest is this crate's (`KeyWriter`), hashed only for a file whose stamp moved, the bytes dropped at once (corpus decision 3); `SavedStamp`, `FileObservation`, `Observations`, `InputScope`, `RequestInputs` stay here; "only for a file whose stamp moved" is a stamp shortcut, which the findings-only store (mechanisms.md M26, KEEP) does not have: a keeping run feeds every listed file's bytes to `KeyWriter` for its key, as K does (`kept.rs:384-397`; section 11, ), and no corpus read hashes (M30) |
| K `tree` (a walk of the whole tree into the scope key) | ADV: dropped; lint records the corpus's `observed` entries in `whole` and re-observes them (5c) |
| K `build_identity` | not carried: the identity is build 139's read (decision 2) |
| the tip's build-id read (`stored.rs:446-454`) | here: `factory::running_build`, called once by the edge (ledger L57); the reader names beside it (`:456`) are lint's scope-key fields |
| K `take_not_file_local` (the session reports it) | domain/programs (`Programs::cut`: a rule with no cut is file-local) |
| the tip's four store files (2,949 lines) | not carried (decision 1) |
| the SDK's `CallCache` key digests | `KeyWriter`; its whole-call memo is inbound/lint's to keep or drop |

### 5f. Checked against the five points and the owner's rules

One port, one path: there is one cache (no `Cache::Session` second store). No layout word: no table, column, row or
cell type crosses; records are bytes. Nothing is looked up while a rule runs: lint reads the snapshot before any
program is prepared. Crossed once per lint call (read, keep); scope and file look-ups are reads of an owned value.

### 5g. Public items, the three sides and the draft

| Side | Public items for the concept | Stop being public / go |
|---|---|---|
| main `f4ae3bd802`, core `lint_store` | **21** (26 with variants), plus 24 in `values::domain::stores` | 10 gone (`ReadStore` and its 7 methods, `OldRowBatch` and its `read`), `stored` and `postcard` replaced; the rest renamed in |
| tip `2a207464c`, the four store files | **160** declarations, no trait, plus the SDK's `Cache` (1 + 2 variants) | all 160 |
| K `ba657e79b`, `kept.rs` | **1** (`files_evaluated`, bench-hooks) plus `Cache::Session` | the variant goes (decision 1) |
| drafted | **65 lines** (13 USE CASES, 46 PORTS, 6 FACTORIES) | — |

### 5u. Domain pattern

- **Renames followed**: none reach this crate's lines (it names no domain interface).
- **nu-hex 0.4.0** (tm-entries.md 5b): `src/domain/records/` is a concept. Its interface `Records` (crate-internal) is
  what the file adapter's on-disk form asks of the record format: `read` (a `KeptScope` from the body through
  `RecordReader`, or `RecordTruncated`) and `write` (a `KeptScope` into the body through `RecordWriter`). Lint makes the
  keys with `KeyWriter`; the adapters read a key as its 16 bytes, so `Records` has no `key`. `RecordsService` is
  stateless; the file adapter's schemas call it statically. Values move out of `types/`:
  `records/{kept,key_writer,record_reader,record_writer}/value.rs`; `SCOPES` is `records/kept/constants.rs`. Five tests:
  callers = the file adapter (memory holds a `Kept`; discard keeps nothing); crossed once per record or scope, never per
  byte; fixture = the real service over a few bytes (pure); second backend = none: the record format stays private
  because every call on it is per row (N52), so it is not a part to swap; no `Option`, no bare primitive.

### 5t. Tastemaker

Every line obeys the rules of tm-entries.md section 5.14 that reach this crate (`crate-cache`, `nu-hex-cache`, `idiomatic-rust`;
tm-entries.md):
rows V12, V67 (cache's part) and V85 FIXED.

- **No bare integer, bytes or text** (V12; errors too, owner): `KeyWriter::field(KeyField)`,
  `RecordReader::bytes -> RecordBytes`,
  `RecordWriter::bytes(RecordBytes)`, `number` in and out as `RecordNumber`; `CacheError`'s `directory` is the
  `CacheDirectory` the edge
  gave and its `reason` a `CacheFailure`. Same encoding, same bytes on disk.
- **No flat factory** (`factory-calls`, V67): `ryo_cache::outbound::cache::factory::discard`,
  `ryo_cache::outbound::cache::factory::file`, `ryo_cache::outbound::cache::factory::memory`; only an edge's
  composition names them.
- **Behaviour values** (V85): `Kept` (`find`, `put`), `KeyWriter`, `RecordReader`, `RecordWriter`.
- `no-persist-toggles-in-ports`: the port has no toggle; `keeps` is gone (F4), and a one-call process makes no key
  because it composes lint's `off()`, not because lint asks (perf row 10).

**Files.**

- `src/lib.rs`: `pub mod outbound; pub mod domain; #[cfg(test)] mod cases;` and the flat re-exports of the PORTS and
  FACTORIES types (moves.tsv row 4). There is no `src/inbound/`: the cache declares one port, `CachePort`, and lint uses
  it directly (decision 8); the trait, its forwarding impl and the contract sit at the port.
- `src/outbound.rs` (`pub mod cache;`), `src/outbound/cache.rs` (its `mod` lines: interface, types, errors, factory,
  `pub(crate)` adapters, test-only fixtures), `cache/interface.rs` (`CachePort` and the `Box<C>` forwarding impl),
  `cache/fixtures.rs`, `cache/fixtures/contract.rs` (`check`: the case table every adapter runs),
  `cache/fixtures/fake.rs` + `cache/fixtures/fake_test.rs`, `cache/types.rs` (`CacheLocation`, `CacheDirectory`,
  `BuildIdentity`, `CacheFailure`, `CachePoint` and its `From<CachePoint> for PointName`; no `CacheKeeping`, F4),
  `cache/errors.rs` (`CacheError`), `cache/factory.rs` (`discard`, `file`, `memory`, `running_build`),
  `cache/adapters.rs`,
  `cache/adapters/{discard,file,memory}.rs` + `cache/adapters/{discard,file,memory}/adapter.rs` (`CacheDiscardAdapter`,
  `CacheFileAdapter`, `CacheMemoryAdapter`, pub(crate)) + `adapter_test.rs`, `cache/adapters/file/constants.rs` (`FILE`,
  `MAGIC`), `cache/adapters/file/schemas.rs` (+ `schemas_test.rs`: the on-disk form).
- `src/domain/records.rs`, `records/interface.rs` (`Records`) (nu-hex 0.4.0, concept 0.2.0, PATTERN.md),
  `records/service.rs` (+ `service_test.rs`: `RecordsService`, `impl Records for RecordsService`), `records/types.rs`
  (`KeptKey`, `KeptRecord`, `KeptScope`, `ScopeLookup`, `RecordTruncated`, `KeyField`, `RecordBytes`, `RecordNumber`);
  values `records/{kept,key_writer,record_reader,record_writer}.rs` + `records/<name>/value.rs` + `value_test.rs`;
  `records/kept/constants.rs` (`SCOPES`).
- `tests/points.rs` (every point entered and left), `tests/allocations.rs` (the dhat allocation test, its own binary).

**Surface.** Owner: "the ONLY contracts that we should see are the use cases". USE CASES: none of its own, only the
point type `CachePoint`. PORTS: the port `CachePort` (`read`, `keep`) and the `Box` impl, the kept values and the record
codecs (`Kept`, `KeptKey`, `KeptScope`, `KeyWriter`, `RecordReader`, `RecordWriter`, ..): lint writes and reads its
records with them (decision 9); `CacheError` with `CacheDirectory` and `CacheFailure`. FACTORIES: `discard`, `memory`
and `file(..)`, which answer `impl CachePort`, `running_build()`, with `CacheLocation` and `BuildIdentity`. The
contract and the fake sit beside the port.

## 6. Proof it brings

**Carried as they are, restated against `CachePort`** (one case table, `fixtures/contract.rs`, run by `file`, `memory`
and `discard`):

| Proof | Source | Fate |
|---|---|---|
| `a_store_nothing_was_kept_in_is_empty` | main `contract.rs:56` | carried |
| `what_was_kept_is_what_is_read` | main `contract.rs:62` | carried (a `Kept` of two scopes round-trips) |
| `the_last_keep_stands` | main `contract.rs:68` | carried |
| `a_run_keeps_against_the_store_it_read_whatever_another_run_kept_after` | main `contract.rs:100` | carried: the last whole keep stands |
| `a_file_no_language_could_parse_reads_back_with_what_was_said` | main `contract.rs:74` | restated in lint (what a record says is lint's) |
| the bucket, word, staged and old-row cases | main `contract.rs:81, 88, 94, 106, 112` | dropped with what they test (no words or tables kept) |
| `a_damaged_store_answers_as_if_there_were_none` | tip `lint_cache.rs:169` | restated here as a port case (a truncated or bad-checksum file reads empty); the SDK test stays |
| the 11 postcard adapter tests | main `adapter_test.rs`, `*/schemas_test.rs` | dropped: the postcard tables go |
| the tip's 7 store tests | tip `stored.rs:1519-1598`, `request_answers.rs:533-624` | dropped with the whole-session store (decision 1); `both_timestamps_must_precede_the_snapshot_tick` is corpus's if it keeps stamps |
| K's `kept.rs:736` dependency test | K | lint's (with corpus reads) |
| `lint_cache.rs`, 7 at the tip, 10 at K (union: 11) | tip, K | the SDK's end-to-end proof of `cache::at`: edges/sdk's tests.tsv carries the tip's 7 and K's 4 (ledger L43); K's `the_store_holds_the_findings_and_no_session` is the check that no plan or column is kept (decision 4) |
| the 2 command-line replay tests on the cache | main and tip `filesystem.rs` | stay at the edge |
| Tastemaker `the_lint_store_holds_every_file_read_and_one_edit_keeps_the_rest` | main only | restore, against the findings store; not run in this build (ledger L43: Tastemaker measures the old SDK until it moves) |

**Missing, to write at lint** (inbound/lint's tests.tsv, ledger L43, with `a_lint_call_reads_once_and_keeps_once` and
`a_record_is_current_only_while_the_files_the_project_read_observed_are_as_they_were`): an unchanged rerun replays
the cross-file rules' answers from `whole` and evaluates none of them; after an edit of any one file, or of an observed
project file, they all run again; their replayed answers equal a cold run's. Planted bug: replay `whole` on a
partial hit -> the one-edit case.

**Missing, to write** (new port cases): another build's store reads empty; a keep beyond the adapter's limit drops the
least recent scope; `discard` reads empty after a keep; two field lists differing only at a boundary give two keys
(`["ab","c"]` against `["a","bc"]`); a record reads back field by field and a truncated record reads `RecordTruncated`;
a keep is
atomic (a reader opened before it sees the old snapshot); keeping the snapshot just read writes nothing (the file's
modification time and inode stay, as K kept.rs:714), a `Box<dyn CachePort>` over each adapter passes the whole case
table, and `running_build` answers one identity twice. Planted bugs and the case that catches each: always write on
keep -> the unchanged-keep case; drop the length
prefix -> the boundary case; skip the checksum -> the damaged case; keep without fsync and rename -> the atomic case;
drop the build -> the other-build case; evict the most recent -> the limit case. Not observable at the seam: that
`keep` is on disk before the process exits (argued by fsync; the SDK test `a_lint_leaves_what_the_cache_keeps_on_disk_
before_it_returns` holds it end to end).

## 7. Perf gains it carries

From `perf-gains.tsv`, every row whose crate column names cache:

| Row | State | Measured | What in the draft keeps it |
|---|---|---|---|
| 2 (bench composition in the product; the kept store holds the whole session) | live; defect | Django store 690 KB -> 290 MB, fastapi 53 MB, dagster 518 MB | The composition half is the SDK edge's (row 52) and untouched. The store half is the defect, and the draft removes it: no call takes a plan, a table or a frontier block, so the store holds findings per file and per scope (K: 0.84 to 3.7 MB on Python). Depends on: records only, decided by lint; the edge picks the store (owner D4) |
| 10 (per-request hashing and a whole-call cache, `b640148be`) | live, unjustified | +600 M instructions; 205 of 46,831 calls reused | A one-call process composes lint's `off()`, which makes no key; one `KeyWriter` field per rule text (K hashes the text, not its debug form: warm 0.6 -> 0.02 s on fastapi, `ba657e79b9`). ADV: K hashes every rule's text into every request's scope key (`kept.rs:346-361`) and the request's other fields as `format!("{:?}")` (`:340-344`); under the draft lint makes one `KeptKey` per distinct rule text once per load and feeds its 16 bytes as one field to each scope key, and feeds the other fields as bytes, not debug text, so a call of many requests over one pack hashes each text once. The whole-call memo is not kept between runs, so it is not here; inbound/lint keeps or drops it on its own measurement |
| 14 (warm store: findings by file version, full hit before preparation) | live | unchanged rerun Django 62.0 -> 32.1 ms, dagster 104.5 -> 49.6 | `read` once, then scope and file look-ups before any program is prepared (ADV: so the file keys, which need each file's bytes, are made before `load`; those reads are the scan's reads, not a second pass), and on an unchanged rerun `keep` writes nothing (5a; K `kept.rs:714`). A full hit prepares nothing only if the cross-file rules' answers are kept too: K runs them every rerun (Django 87 ms); `KeptScope.whole` holds them, replayed when every file key hits and the observed project files are current (section 5b', part of the draft since review B6). **Not measured**: decision 6 |
| 48 (fused engine: compiled program cached, kept copies) | lost | compile 62.5% of a one-file run | nothing here: programs are never kept between runs (programs sheet decision 1 drops main's plan cache) |
| 53 (findings-only kept cache, K) | parked: ba657e79b | fastapi 840 KB, 23 ms, 301 ms; Django 2.6 MB, 87 ms, 475 ms | this draft is K behind a port: the file key is scope, name, mode and content digest; only file-local programs are replayed (lint reads it from `Programs`); 8 scopes. ADV: K's figures include its no-write on an unchanged store, its stat per file and its tree walk; the draft keeps the first (5a) and drops the other two (5c), so each warm cell should be at K's or below; not measured (decision 6) |

**The gains this crate must make room for:** the small kept store (row 53) is the draft. The shared prepared plan is not
this crate's. **What the draft does not reach:** the one-edit bars (Django 177 ms; K 475 ms). The remaining cost is the
7 cross-file Ruff programs re-run over every file; keeping each file's cross-file contribution would be needed to cut
it,
and that is the frontier columns the project sheet's decision 3 keeps out of the cache. The bar stands; reaching it is
a stage 3 item for the cross-file phase, not a change to this port (decision 5).

**History, against the draft (aim 3).** Would have landed inside this crate alone: `fc1631d5b1` (fewer shards for small
tables), `cdde3779e1` (digest a short key at once), `1654f52371` (append only changed records), `9d7c6fc751` (one
bounded append table): adapter and key internals. Would still have crossed: `ba657e79b9` (which fields go in the key:
lint), `b640148bed` (request read, hashing and the store: SDK, lint, here), `964de529e7` (what the driver hands the
store), `e4cb337bc1` (lint's replay plan with the executor's file-local report), `897419e522` and `a198051797` (frontier
blocks: no home under the draft).

## 8. Benchmarks that cover it

| Benchmark | What it calls in this concept today | After the draft |
|---|---|---|
| the lint images `vec`, `vec_ts`, `vec_rust` (`executor/benches/lint_image`) | `sdk::Cache::At(request.root.join(".ryo_cache"))` when retaining, else `None` (`main.rs:121-125`) | the warm and one-edit images pass `ryo::linter::cache::at(dir)` (`cached(file(..))`); the image that replays the check passes `cache::memory()`; the cold cells' images pass `cache::off()` (owner D4); measures the warm, one-edit and store-size cells against the findings store |
| the `tm` image and Tastemaker's check | `ryo::linter::Cache::At(...join(RYO_STORE))`, `None` on a dry run (`tastemaker/.../adapters/ryo/schemas.rs:533-535`); the `--tm-batch-retained` bench entry uses the whole-session store | `cache::at` for the check, `cache::memory()` for the dry run (owner D4); the retained entry has nothing to open (decision 1) |
| the benchmark crate's local engine adapter | `WorkerState::Retained(path)` -> `Cache::At(path.clone())` (`benchmark/.../local/adapter.rs:190-192`) | `cache::at(path)` |
| main's adapter bench `core/benches/performance/lint_store` | the three factories | **restore**, over `file`, `memory`, `discard`: `read` and `keep` of a store of N scopes and M file records |
| the retention matrix `crates/ryo/benchmarks/retention/edit_matrix.py` | reads `.ryo_cache/findings.postcard` (stale on the tip and on K) | point it at the file `file()` writes; until then it measures nothing of the cache; the file it must read is `.ryo_cache/findings.bin` (the file adapter's `FILE`, constants.rs from `kept.rs:25-29`); the script is benchmarks' (its moves.tsv row, path-only today), listed for the reconcile pass in the contract review |
| Tastemaker `benchmarks/project/store_matrix.py` | a "closed-contribution" row of the kept store (project sheet) | changes meaning: no carried rows are kept |
| Ruff, Oxlint, Clippy parity suites | `Cache::None` | the store benchmarks' pages name for each (owner D4: `cache::memory()` for a linter called again, `cache::off()` for one call) |

```text
sdk::Cache::At(request.root.join(".ryo_cache"))  @2a207464c:crates/ryo/crates/executor/benches/lint_image/main.rs:122
Cache::At(path.clone())  @2a207464c:crates/ryo/crates/benchmark/src/outbound/engine/adapters/local/adapter.rs:192
ryo::linter::Cache::At(std::path::PathBuf::from(&*store.directory.0).join(RYO_STORE))  @2a207464c:crates/tastemaker/crates/core/src/outbound/analysis/adapters/ryo/schemas.rs:533
```

G2 (): the gate reads no stderr key or tracing event of this crate. `window-warm.py` reads the store's size as the
bytes under `.ryo_cache` (`size(store)`) and whether each run's output equals the cold one; the file adapter writes
only `findings.bin` (and its temp file, renamed) under `CacheLocation.directory`, which the SDK sets to the `Cache::At`
directory, so the store cell measures this crate's file. K's `files_evaluated` counter stays with the SDK's hooks (5e).

## 9. Checks

IMPORTS: measure
IMPORTS + measure: the crate's services take the injected kit `I: ryo_measure::instruments::interface::Instruments`
(each crate's spec.md section 9; PATTERN.md section 9)
CROSSED: per request (one `read` and one `keep` per lint call)

- Imports: `measure` alone (the injected kit; the draft names no other domain type: keys and records are the cache's
  own). Outside: `blake3` (K and the tip both use it), `object` (build 139's build-id read, `running_build`),
  `thiserror`. Reading and writing `CacheLocation.directory` and reading the running executable in `running_build` are
  the only I/O.
- Layout words: none. No `Vec<Vec<u64>>`, table, column, row or plan type in any signature.
- Crossed: `read` and `keep` once per lint call; `Kept::find` once per request and a map look-up per file, both on an
  owned value (no port call).
- Generic or `dyn`: lint's `cached<C: CachePort + 'static>(C)` holds the store generically; lint holds that adapter as
  `Arc<dyn KeptRunPort>`, crossed once per lint call; not a hot path. `RecordReader`,
  `RecordWriter` and `KeyWriter::field` are concrete and `#[inline]`
  (called per finding field from lint's crate).
- Tastemaker: new `crate-cache` and `nu-hex-cache` entries; the two shared rules `one-cache-one-engine` and
  `digest-not-stamp-alone` apply as they are; the SDK spec's `ryo::linter::Cache` re-export stays.

## 10. Decisions for the owner

1. **The whole-session store: drop it, not keep it under `bench-hooks`.** Example: the tip's `Store` (53 public fields,
   33 methods, 11 over the driver's `Batch`/`World`, `stored.rs:367`) and K's `Session(PathBuf)` (`types.rs:86`). Why:
   it
   cannot sit behind a port without the driver's types, it is a second path (five points: one path), and it is the
   cause of row 2's 100x store. What we get: 2,949 lines go; one cache; benchmarks that used `retained` lose that mode.
   What we lose: its warm figure (Django 32 ms against K's 87 ms; build 139's nf139 warm cell is 85.8 ms); the 32 ms is
   not restored (gate-outcome.md). **My pick: drop.**
   Accepted (owner: accept all picks for now): the whole-session store is dropped: one store.
2. **Who makes the build identity, and from what.** Example: main's edge passes `CARGO_PKG_NAME` and version
   (`cli/src/resources.rs:85-87`: a rebuild without a version bump reuses old records); the tip reads the executable's
   build id or hashes the whole executable inside the store (`stored.rs:446-455`); K hashes the version, the
   executable's size and modification time (`kept.rs:463-475`: a stamp, which `digest-not-stamp-alone` forbids in
   spirit though its query would not see it). Why: a wrong identity replays another build's findings. What we get: one
   definition, made once. **My pick: the edge makes it once, the tip's way (build id, else blake3 of the executable),
   and hands it to `file`.** ADV, the cost: the edge makes it once per process, and a command-line run is one process,
   so the fallback (`stored.rs:454`, the whole executable read and hashed) lands in every warm run; at tens of MB it
   can exceed fastapi's whole 23 ms warm run. Recommend: require the build id (the workspace's link arguments emit it;
   the gate fails a binary without one), keep the fallback only for a host that strips it, and time the warm cell with
   the identity in (decision 6).
   Accepted (owner: accept all picks for now): the edge makes the build identity once, from the binary's build id (a
   hash of the binary only if a host strips the id), handed to `file`. Ledger L57 places the read in this crate:
   `factory::running_build()`, which the edge calls once (the SDK holds no `object` or `blake3`); it answers
   `CacheError::Unidentified` when the executable cannot be read (decision 15, ledger L79).
3. **An unchanged rerun replays the cross-file rules too (section 5b').** Example: K runs the non-file-local rules on
   every rerun
   (`kept.rs:122`), so Django's warm run is 87 ms against the 32 ms bar. If every file key of a scope hits and the
   observed project files are current, those rules' inputs are unchanged, so their last answers can be replayed from
   `KeptScope.whole`. Why: it is row 14's "a full hit prepares nothing". What we get: no port change (one record more
   per
   scope); unmeasured. **My pick: yes, with a K-style test that a rerun after an edit of any file runs them again.**
   Accepted (owner: accept all picks for now): an unchanged rerun also replays the cross-file rules, with a test that
   editing any one file reruns them all.
4. **Records are bytes the cache frames; their contents are lint's.** Example: K's `write_answer` writes a `Finding`
   (`kept.rs:568`), the SDK's type, which outbound may not import. Alternatives: move a finding's vocabulary down to a
   domain crate so the cache can type its records; or make the port generic over a record type lint supplies. Why: typed
   records would hold "no plan or column is kept" by the compiler; bytes hold it by K's test
   `the_store_holds_the_findings_and_no_session` and by the store size in the bar table. What we get with bytes: no Ryo
   import and a port that does not change when lint's report does. **My pick: bytes, with that test carried.**
   Accepted (owner: accept all picks for now): records are plain bytes the cache frames; `lint` decides what they say;
   a test that the store holds findings and nothing else.
5. **Confirm, from the cache side, that no file's cross-file contribution is kept** (the project sheet's decision 3).
   Example: the tip's frontier blocks are 48.9 of fastapi's 53 MB (bead) and they are what made one edit cheap to
   replay. Why: keeping them breaks the 2.48 MB store bar; not keeping them leaves one edit at K's 475 ms on Django
   against the 177 ms bar, whose figure came from a store that replayed cross-file findings with no guard. What we get:
   the size bar holds and the port stays small. **My pick: confirm.** Made (owner: make it now): confirmed; no
   contribution is kept (mechanisms.md M26). Measured at the gate: one edit on Django no worse than build 139's nf139
   2,313.2 ms beyond its noise floor (gate-outcome.md;
   checks/stub-workspace.py; the stage-3 bar is 177 ms; K measured 475 ms, so the cross-file phase must close that gap,
   a check on project, not a choice here).

6. **The warm and one-edit cells are measured at the gate.** Example: the warm and one-edit cells of the bar table, run
   on ba657e79b (K)
   plus section 5b', against build 139 (Django warm nf139 85.8 ms, one edit nf139 2,313.2 ms; stage-3 bars 32 ms and
   177 ms; K 475 ms). Why: aim 1, every cell at
   build 139 or better, and 5b' is unmeasured; the project sheet's decision 3 depends on the same figure. What we get:
   this sheet and the project sheet agreed on figures.
   Measured at the gate: Django warm rerun and one edit no worse than build 139's nf139 figures (85.8 ms and
   2,313.2 ms, one worker, window-warm.py) beyond their measured noise floor, build 139
   re-measured in the same window (gate-outcome.md), with 5b'; a check, not a choice (the stage-3 bars 32 ms and 177 ms
   are not the gate).
7. **Tests of the dropped whole-session store.** Example: ten dropped rows (`stored.rs` 3,
   `request_answers.rs` 2, `observations` 2, `validated_frontiers` 2, `stores` 1) rest on "Accept all picks for now is
   good"
   applied to decisions 14.1 (drop the whole-session store) and 14.4 (the store holds findings only). **Recommend:
   confirm;
   the code they test is not built.**
   Accepted (owner: sure.): the eleven rows stay dropped with the code they test.
   Among them `both_timestamps_must_precede_the_snapshot_tick` (`request_answers.rs:606`): no work order carries a
   stamp rule
   (section 11), since the small store hashes every file and keeps no stamp.
8. **Where the cache's calls are declared, and who calls them.** Example: a use-case trait in this crate with lint
   declaring the same calls again makes the cache's adapters implement an inbound trait, which nu-hex 0.4.0 forbids
   ("domain and outbound → no other architectural layers", `layer-matrix`); and lint cannot declare the port the cache
   implements (an outbound crate may not import an inbound one). So the cache declares
   `ryo_cache::outbound::cache::interface::CachePort` (`read`, `keep`) under PORTS, and its adapters implement it
   inside `outbound/`. Accepted (owner, D4: "cache was one of our crates and concepts" / "we've worked hard to
   avoid ... many paths and just hve a single one"; the callers named are the PM's application): inbound/lint's
   `kept_run::factory::cached(C)` is the only caller of `read` and `keep`; the product composes `memory` or `file` into
   it; `discard` is the tests' null store (spec.md section 9). Lint asks its kept-run port on every call and never
   branches on the store it holds.
9. **Whether the key and record codecs count as reachable from the use case (A2).** Example: `KeyWriter`,
   `RecordWriter`, `RecordReader` and their field types (`KeyField`, `RecordBytes`, `RecordNumber`, `RecordTruncated`)
   appear
   in no signature of `CachePort` or of the types it reaches (`Kept`, `ScopeLookup`, `KeptScope`, `KeptKey`,
   `KeptRecord`);
   lint needs them to make the keys `Kept::find` and `put` take and to write and read its records (decision 4: bytes
   the cache
   frames). Options: (a) read A2's "reachable" as taking in the one builder and reader of each reachable type, and keep
   them
   public; (b) make them private and let lint frame its records and hash its keys itself (lint imports blake3; the frame
   defined twice, once to write in lint and once to check in the file adapter); (c) hang the builders off reachable
   types
   (`KeptRecord::writer()`), which `types.rs` forbids (no inherent impl) and which changes the probe's calls. Why: A2 as
   written leaves public only what a contract signature reaches. What we get with (a): one definition of the key and
   the frame, no line changed. **My pick: (a).**
   Accepted (owner: accept all picks for now): the key maker and the record writer and reader stay public: checklist A2
   counts the one builder and reader of a reachable type as reachable, so `lint` neither hashes nor frames on its own.
10. **How a keep knows the store is unchanged.** K re-reads the file and compares its first 32 bytes with the new
    checksum (`kept.rs:714`); an earlier draft held the read checksum in `Kept` instead, a mechanism no decision
    records. Made, a reading of the code: K's way. A keep after another run's keep writes, so the last keep stands.
11. **The record frame.** K's number is 8 bytes little-endian and a byte string is its length then its bytes
    (`kept.rs:482-488`, `:528-542`). Made, a reading of the code: one frame, K's; K's one-byte tags are lint's and are
    written as numbers.
12. **Where the scope limit is applied.** K drains past `SCOPES` once, before publish (`kept.rs:184-186`), not at each
    push. Made, a reading of the code: `put` evicts nothing; both adapters keep what `Kept::recent` yields; `SCOPES` is
    `Kept`'s (`records/kept/constants.rs`).
13. **The on-disk form.** K writes each answer's fields inline and the build as 32 raw bytes (`kept.rs:687-710`); under
    decision 4 a record is bytes lint writes. Made, structure: this crate's form (moves.tsv, schemas.rs row), not K's
    bytes; another form reads empty, as another build's does.
14. **`Kept`'s derives.** Made, structure: Clone, Debug, Default, PartialEq, Eq (ledger L45; `Default` so a fake
    outside the crate answers an empty store, `fit.rs`).
15. **When a build that cannot be identified is answered.** Build 139's read fails on `current_exe()?`, `File::open(..)?`
    or `fs::read(..)?` (`stored.rs:447-454`) and refuses inside the first lint call (sdk `session/entry.rs:297`). Made,
    structure (who composes the store): `running_build() -> Result<BuildIdentity, CacheError>` with
    `CacheError::Unidentified { reason }`, build 139's text, no panic and no fallback identity; the edge composes the
    store, so the SDK's `cache::at` returns the `Result` and the failure is answered at composition, before the first
    `lint`. The moment moves from inside the first lint call to composition (ledger L79).

## 11. Not checked

- No figure here was re-measured; all come from and `engine/STATE.md:8610-8613, 8865, 10975`.
  Section 5b''s warm figure is a claim, not a measurement (decision 6).
- K's 762 lines were read in parts (`1-260, 320-480, 636-730`); lines 260-320 (`replay`'s merge) and 480-636 (the
  encoders) were not read line by line. The split in 5e ("about 220" and "about 400" lines) is an estimate by function.
  read to the function boundaries (`kept.rs` at ba657e79b, 762 lines): this crate's part is `field` (:422-427),
  `Writer`, `Reader` and the answer codec (:479-639), `load` and `publish` (:640-728), 256 lines plus the file form's
  constants and types (:25-94); lint's part is `execute`, `remember`, `replay`, `plan`, `dependencies_current`,
  `file_of` (:95-421) and `tree`/`normalized` (:428-462), 362 lines; `build_identity` (:463-478) is made once at the
  edge (mechanisms.md M29); tests :729-762.
- That the old image's `retained.rs` had no file-local guard rests on a grep of that file for `local`, `cross`, `guard`
  (no such check) and on the bead's note; its 770 lines were not read. read: `check`
  (`@ab8b13b6cc:crates/ryo/crates/engine/benches/vec/retained.rs:626` on) reuses a file's kept answer whenever its key
  matches, the key being `file_key(scope, name, mode, version)` (:513), and asks nothing of whether a rule reads other
  files; `local` (:232) is a path test (relative, no `..`), not a guard. So it had no file-local guard.
- Main's `ryo_values::domain::stores` items were counted (24), not read one by one; which of the tip's 27 are still read
  by anything (`core/src/inbound/use_cases/lint/types.rs` and `core/src/outbound/language` name the module) is not
  checked; their fate is the values split's.
- The count of callers on main (core 12, sdk 4, cli 4) excludes tests and fixtures by file name; 19 cli files and 35
  core files name the port in all.
- `memory()`'s product caller: the SDK's `cache::memory()` (owner D4). Main's SDK `query run` used it
  (`sdk/src/resources/query/run/composition.rs:101`); at 2a207464c there is none: the only `.memory()` calls under
  crates/ryo and crates/tastemaker are `process.memory()` in the two distribution benches
  (`distribution/benches/resources.rs:213`), a different method.
- How the tip's `retained` Tastemaker mode is switched (`TM_CHECK_SESSION`, `--tm-batch-retained`) was taken from the
  bead; no file at the tip was found by `git grep` in `crates/tastemaker/cli/src` or the analysis adapter. by the bench
  entry's flag: `crates/tastemaker/benchmarks/project/live/tm_main.rs:42` matches `--tm-batch-retained` (usage at :4:
  `--tm-batch-retained ROOT MANIFEST OUT`); `store_matrix.py` drives it.
- The stamp rules from `request_answers.rs` (`older_than`, both timestamps before the run's start) are named here, not
  drafted; the corpus sheet (now written) leaves them to this one as keeping policy. The draft keeps no stamp shortcut
  (section 5c), so no rule is needed yet; not agreed between the two sheets. If one is drafted, both times exist only
  for a file read from disk (corpus' `Stamp.origin` is `FileOrigin::Disk { identity, modified, changed }`; a `Given`
  file has neither and is always hashed; no Option, reconcile), and a stat answers `PathStat::Found(StampedEntry)`
  or `Missing`, not a `CorpusEntry`. settled: the findings-only store (mechanisms.md M26, KEEP) keys each file by the
  hash of its bytes with the scope, path and mode
  (`@ba657e79b:crates/ryo/crates/sdk/src/resources/linter/lint/kept.rs:384` to :397), with no stamp shortcut, so no
  stamp rule is drafted or needed; `older_than` belongs to the whole-session store M26 replaces.
- ADV: the adversarial review added three quotes (`kept.rs:714, 726`; none other) and re-checked them; it did not
  measure anything, and the "observed entries instead of the tree walk" fix (5c) rests on the corpus sheet's
  `observed` line, not on a trace of every existence check the project read makes.
- `check-quotes.py` over this folder: 110 quotes, 0 failures. `check-graph.py`: no failure from this sheet (four from
  other sheets naming crates with no sheet yet). `check-types.py`: this listing's only clash is the variant
  `CacheError::Unreadable` against variants of ryoql and corpus (the script counts enum variants as types).
  `check-ledger.py`
  was not run (no ledger yet).
- The corpus draft (`outbound/corpus/api.txt`, written while this sheet was) was read only for `FileVersion`, `Stamp`
  and its line on the tip's `Stamp`; the two sheets have not been reconciled line by line.

## Reconciled with the other crates

What the other crates' sheets need from this one, as it stands in api.txt:

- inbound/lint: `kept_run::factory::cached<C: ryo_cache::outbound::cache::interface::CachePort + 'static>(C)` is the
  only caller of `read` and `keep`; it uses `Kept` (Clone, Default), `KeptScope` (Clone), `KeyWriter`, `RecordWriter`,
  `RecordReader` (ledger L45).
- edges/sdk: `cache::at(path) -> Result<..>` composes
  `cached(file(CacheLocation { directory, build: running_build()? }, ..))`;
  `cache::memory()` composes `cached(memory(..))`; `cache::off()` is lint's `off()` (ledger L45, L57).
- edges/cli imports only `CacheDirectory` (ledger L45). benchmarks' `edit_matrix.py` reads `.ryo_cache/findings.bin`
  (moves row: the builder writes it).

## Profiling

The spec is spec.md section 9; PATTERN.md section 9. Takes the measuring adapter: `factory::discard`,
`factory::file`, `factory::memory` (api.txt). Points: one `CachePoint` enum on the listing with
`From<CachePoint> for PointName` (no `cache.keeps` point: `keeps` is removed, F4):

- `cache.read` (`Read`)
- `cache.read.io` (`ReadIo`)
- `cache.read.decode` (`ReadDecode`)
- `cache.keep` (`Keep`)
- `cache.keep.encode` (`KeepEncode`)
- `cache.keep.io` (`KeepIo`)

No point here (one line per place: per cell, per row, per element or per token; measured out of process by crate):

- `Kept::find` (a scope looked up): none: per-element
- `Kept::put`: none: per-element
- `KeyWriter::field` / `key` (blake3 over key fields): none: per-element
- `RecordWriter::number`/`bytes`, `RecordReader::number`/`bytes`: none: per-element

Swappable parts injected through `new`: the store itself (file, memory, discard).

The record format (`Records`) stays private, on one line: every call on it is per row or element (`read` per record,
`write` per scope; K kept.rs:640-683, :684-728), so it is not a part worth injecting (PATTERN.md section 9
rule 5). N52
