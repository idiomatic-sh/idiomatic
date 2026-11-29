# corpus: one page
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132; the Tastemaker finding `plugin-schemas` on `path_globs/schemas.rs`): the path globs (`PathGlobsUseCase`, `Glob`, `PathGlobs`, `PathGlobsError`, `globset()`, the globs fake and contract) move whole to lint, whose `PathGlobsPort` they answer; this crate keeps the files. Sections below that name them are the record; the promise is lint's (its promise 7).
REVIEW 29 Nov (bead ryo-fmx3.1.13.23.4.155; review.md): the contract cases now sit beside the use case, the public lines are 47 use-case lines and 5 factory lines (no port), the disk-call tests are the disk adapter's, and the syscall gate runs on the linter benchmarks against build 139. Decision 7 is new.

**What it does.** Owns the files a request covers, as the disk or the caller has them: lists them, reads one, says
whether a path is there. (Picking which of them a rule's path globs name is lint's, DATAFLOW 29 Nov.)

**Where that code is today.** The designed homes still exist: the corpus port and its disk adapter in `core` (551 lines),
path-glob matching in `execution` (117) and the file types in `values` (184). But the run goes around them: the executor
reads, stats and checks the disk itself in seven places, and the SDK has its own, faster path-glob code (`PathFilter`).
The memory adapter (files given as text) and both fakes were deleted for having no caller. The new crate puts it all back.



**How it is measured.** Its services take the measuring kit through `new` (`factory::ignore`, `factory::memory`) and call it at 6 named points (`corpus.inventory`, `corpus.inventory.walk`, `corpus.read`, `corpus.stat`, ..); never inside a per-cell, per-row, per-element or per-token loop. The product and gate images hand it `InstrumentsOff` (every tool off, the run counters included), so it costs nothing there [changed: PRODUCT-ALLOFF 29 Nov: owner "wrong" on O8: was the gate kit, every tool off but build 139's run counters]. Parts that can be swapped are injected too (1). Everything below the points is measured out of process by crate; its bench drives it through its public factories. [changed: RECHECK 29 Nov: J3: corpus has factories, no `new`] [new: PROFILING 29 Nov] [changed: SIMPLER 29 Nov: owner "simplify it"]

## The public API

Everything another crate can use. Simplified from `api.txt`, which is the exact form a builder must match.

Three kinds, shown apart (bead ryo-fmx3.1.13.23.4.115, owner 28 Nov: "the ONLY contracts that we should see are the use cases"): USE CASES is the contract this crate offers; PORTS the contract it needs or implements, with what an implementer must build; FACTORIES is not a contract, only the wiring an edge calls. Everything else is private (api.txt, NO LONGER PUBLIC, gives each reason).

### USE CASES

```rust
// None: corpus offers no use case. Its one port, `CorpusPort` below, is what lint, the SDK and the command line hold.
// [changed: FIXES 29 Nov (pick 5's fix applied to corpus, as the cache's): was the use case `CorpusUseCase`, wrapped by lint's own `CorpusPort`]
```

### PORTS

```rust
// The files, at ryo_corpus::outbound::corpus::interface (main's place): implemented by the disk adapter and the memory adapter;
// lint holds it directly behind its two corpus factories (`Box<dyn CorpusPort>`, form C: once per root, once per file).
pub trait CorpusPort: Send + Sync {
    /// Once per request: the files it covers. A listed request makes no disk call at all.
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;
    /// Once per file version, inside the worker that scans it: the bytes, shared, with their stamp.
    fn read(&self, entry: &CorpusEntry) -> Result<FileVersion, CorpusError>;
    /// Per path the kept store checks on a warm run, or when one path is seen under two roots.
    fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError>;
    /// Per project lookup by a language (file, directory, nothing?); asks the disk once per path.
    fn observe_entry(&self, path: SourcePath<'_>) -> ObservedEntryState;
    /// Once per run, for the kept store: every path `observe_entry` asked the disk about.
    fn observed(&self, into: &mut Vec<EntryObservation>);
}
// The cases every implementation runs, beside the port (fixtures feature): check(&impl CorpusPort).
// Path globs: moved to lint with its `PathGlobsPort` (DATAFLOW 29 Nov).
// What goes in and comes out.
pub enum CorpusListing { Walked, Listed(Vec<FilePath>) }
pub enum CorpusEntry { Listed(FilePath), Stamped(StampedEntry) }   // a listed path nothing looked at, or one with a stamp
pub struct StampedEntry { path: FilePath, stamp: Stamp }
pub struct FileVersion { bytes: FileBytes, stamp: Stamp }   // FileBytes: shared behind a private field, bytes() -> ByteSlice, Clone shares
pub struct Stamp { origin: FileOrigin, size: FileSize, executable: ExecutablePermission }
pub enum FileOrigin { Disk { identity: FileIdentity, modified, changed }, Given }   // given as text: no inode, no dates
pub enum PathStat { Found(StampedEntry), Missing }
pub enum CorpusError { Missing { path, reason }, Unreadable { .. }, Unstable { .. }, TooLarge { .. } }
```

### FACTORIES (not a contract)

```rust
// How an edge builds them, once per root per call.
// The factories, at ryo_corpus::outbound::corpus::factory; only an edge calls them (`globset()` is lint's now, DATAFLOW 29 Nov).
// Each takes the edge's measuring kit `I: Instruments` last (PROFILING 29 Nov). [changed: RECHECK 29 Nov: J3: the kit added]
pub fn ignore(root: RootPath, beside: Vec<CorpusFile>, skipped: SkippedDirectories, instruments: I) -> impl CorpusPort;
pub fn memory(files: Vec<CorpusFile>, inventory: GivenProjectInventory, instruments: I) -> impl CorpusPort;
pub struct CorpusFile { executable, path, bytes: FileBytes }   pub struct SkippedDirectories(..);
pub struct CorpusFake;   // fixtures feature: a fake corpus (fields private), `impl CorpusPort for CorpusFake`
```

Also public (PROFILING 29 Nov): `pub enum CorpusPoint { Inventory, InventoryWalk, Read, Stat, ObserveEntry, Observed }`, the crate's measuring points, each with its stable name (`corpus.read` ..). [changed: RECHECK 29 Nov: J3]

## The contract: what it promises

1. **One place touches source files.** Every read, stat and existence check of a source file goes through `CorpusPort`;
   nothing else in the engine opens one. [changed: SEMANTIC 29 Nov (bead .163): was "nothing else in the run opens one",
   which forbade what build 139 already allows a language and what a relation backed by another library (a type checker)
   needs (REVIEW-CHECKLIST.md M2): for a `Repository::Disk` request a language's project reader may read below the root
   itself ("where a language may read what it is not given", language project/types.rs:21 at 2a207464c) and names each
   file it read in `Resolved.consulted` (:57-61), which lint digests to know when to read the project again; a `Given`
   request gives it only what was handed in. No signature changes (semantic.md)]
2. **No disk call it does not need.** A listed request is listed with no disk call; a file's absence, executable bit and
   refusal text all come from its one read (keeps today's drop in stat calls, 119,444 to 57,985).
3. **Bytes are shared, not copied.** A read hands out `FileBytes` (shared behind a private field, never copied); one corpus value serves every request over the same
   root in a call, so a file read once serves them all.
4. **A file rewritten mid-read is refused** (`Unstable`), with one `fstat`, not two.
5. **No stamp is made up.** A listed file has none until it is read; a file given as text has no inode and no dates.
~~6. One path-glob implementation~~: lint's promise 7 now, with the path globs (DATAFLOW 29 Nov).

## How it's enforced

| Check | What it catches | When |
|---|---|---|
| Rust compiler and `Cargo.toml` | `corpus` may depend on exactly 2 crates (`language`, for the file-path words, and `measure`, the kit) [changed: RECHECK 29 Nov: J3: was "exactly 1 crate"]; any other import fails to build. `Send`/`Sync` on the use case is checked too. | every build |
| The listing check | The built crate's generated public API must equal `api.txt` line for line. A new public item or a changed signature fails. | every gate |
| Tastemaker rules | `crate-corpus` and `nu-hex-corpus` (inside: `inbound` → `application` → `domain`/`outbound`, never back). | pre-commit and CI |
| Contract tests in the crate | Carried: the contract (5 rows, run by both adapters and the fake), the disk adapter (17 rows). Restored from main: the memory adapter (11 rows), the corpus fake (2 tests, the only test of `Unstable`). (The globs contract, its adapter's tests and the globs fake are lint's now, DATAFLOW 29 Nov.) To write, in the disk adapter's tests with a test-only count of its disk calls: a listed inventory makes no syscall; `observe_entry` asks the disk once per path; one `fstat` per read; one identity per path under two corpus values. Reading a shared file once per identity is execute's test, where the grouping lives. | `cargo test` |
| The gate against build 139 | Same findings; stat-family calls on the fastapi, hono and ripgrep linter runs no more than build 139's in the same run (the Tastemaker check runs Tastemaker's pinned old Ryo, so it cannot show this crate); no worse CPU or peak memory on the Ruff, Oxlint and Clippy linter benchmarks; the Tastemaker one-worker cell held to its floor. | once, at the end of the build |

## Your decisions (my pick in bold)

### Decided (owner, 29 Nov: "Accept all picks for now is good"; every pick below is accepted, the earlier made and settled ones as they were)

1. `corpus` uses `language`'s file-path words; both are outbound crates. Allow one outbound crate to import another when
   there is no loop? **Yes, write it into the plan**; otherwise the words move down to `relations`.
   Accepted 29 Nov (owner: accept all picks for now): `corpus` imports `language`: one outbound crate may import another when there is no loop, written into the plan.
2. Keep one path-glob implementation, the SDK's fast one, with `select` added? **Yes**, with the scan-equality tests first.
   Accepted 29 Nov (owner: accept all picks for now): one path-glob implementation, the SDK's fast one, with `select` added, the scan-equality tests first.
3. Should every read also compute a content hash? **No**: the corpus gives identity and bytes; the cache hashes only what
   it keeps (hashing every read measured at +600 M instructions).
   Accepted 29 Nov (owner: accept all picks for now): a read computes no content hash: the corpus gives identity and bytes, the cache hashes only what it keeps.
4. Bring back the memory adapter, the corpus fake and the globs fake, deleted for having no caller? **Restore all three**:
   requests that give files as text then go through the port.
   Accepted 29 Nov (owner: accept all picks for now): the memory adapter, the corpus fake and the globs fake are restored.
5. Check a read is stable with one `fstat` rather than one before and one after? **One**: two adds a syscall per file.
   Accepted 29 Nov (owner: accept all picks for now): one `fstat` per read.
6. One corpus value per root per call, with the listing passed to `inventory`, rather than one per request? **One per
   root per call**: requests over one root share reads and disk lookups, as today.
   Accepted 29 Nov (owner: accept all picks for now): one corpus value per root per call, the listing passed to `inventory`.
7. One use case with five calls, or five use cases of one call each? The review checklist says one call per use case;
   Tastemaker allows several when the use case's contract cases sit beside it, as they now do. The five calls share one
   memo and one value per root per call, as build 139's one `Environment` does. **My pick: keep one use case with its
   contract beside it**; five would need four more traits and a way to share the value that no caller asks for.
   Accepted 29 Nov (owner: "sure whatever those look fine"): one use case `CorpusUseCase` keeps its five calls, with its contract beside it; checklist A2 now allows several methods per use case. [changed: FIXES 29 Nov: pick 5's fix applied to corpus: the one use case is now the one port `ryo_corpus::outbound::corpus::interface::CorpusPort`, its five calls and its contract beside it unchanged; lint holds it directly]

## Callers to update

Applied 28 Nov (reconcile). lint step 5: identity from `Stamp.origin`'s `FileOrigin::Disk` (a `Given` file never grouped); cache 11: any stamp rule reads both times under `FileOrigin::Disk` only, a stat answers `PathStat::Found(StampedEntry)`. At the build: the kept store's validity check matches `StampedEntry` (no cache sheet line stats).

**Full detail for a builder:** `sheet.md` (about 720 lines) and `api.txt` (about 175 lines; 66 public lines). [changed: RECHECK 29 Nov: J3: recounted] You don't need them to decide.
