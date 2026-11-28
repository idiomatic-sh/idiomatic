# Adversarial review: outbound/corpus (bead ryo-fmx3.1.13.23.4.65, 28 Nov)
Reviewer: a fresh agent; wrote nothing here. Read: COMMON.md, this sheet.md and api.txt in full, review.md, perf-gains.tsv,
domain/table/spike.md, the listings the interface names (language) and the sheets that call it (lint, execute, cache, sdk,
cli, scheduler, project). Code: MAIN f4ae3bd802 and TIP 2a207464c, read-only. "X" = `crates/ryo/crates/executor/src`.

## Blocking
**C1. A listed corpus's inventory stats every listed file: row 51 undone on the one-worker Tastemaker cell.** The draft keeps
main's `fn listed` (main `ignore/adapter.rs:159-174`, a rayon `par_iter` of `std::fs::metadata` per path) and says "a
listing already stats" (sheet 5b). The tip's run never does: the SDK hands a listed corpus through untouched (`walk.rs:28`
`if !matches!(request.corpus, Corpus::Walked) {`), a lone file is read with no stat at all (`X/check_session.rs:744`), and
the shard-weight stat runs only with more than one worker (`X/check_session/worker.rs:81` `if count <= 1`, then `:117`).
The Tastemaker check is a listed corpus (`check/use_case.rs:584`), batched as many requests per round (row 17), so the
draft adds one stat per listed file per request on the very cell row 51 is measured on. It also keeps `rayon` in corpus,
against the scheduler sheet's one-place rule (scheduler sheet.md:302).
Fix (applied): a listed inventory makes no syscall; `CorpusEntry.stamp` is `Option<Stamp>`, `None` for a listed file;
the stamp comes from the read's one `fstat` (`FileVersion.stamp`); absence only from the read (`CorpusError::Missing`),
exactly the tip's row 51. `CorpusInput::Missing` is withdrawn (nothing could produce it). A caller that must group one
path seen under two corpus values by identity calls `stat` per member, as the tip does (`X/check_session.rs:782`); shard
weights stat only when sharding, as the tip does. Stat count: equal to the tip's on both paths, by construction.

**C2. The observation memo and the read sharing cannot live in a corpus value made per request.** On the tip, every
request of one call with the same authority and overlay shares one root id and one `Environment`
(`session/entry.rs:439` `let root = if let Some(id) = self.versions.get(&*key).cloned() {`), its listed paths are added
to that root (`:471`), and the disk memo is one `Mutex` per environment (`project.rs:591`), cleared once per call
(`entry.rs:375`). The draft fixes the listing inside the value (`factory::ignore(root, listing, ..)`) and lint (B7) makes
one value per request, so the memo is per request, a file version shared by several requests (row 50) has no single
observing authority, and sheet 5b ("a new corpus value for a new round") contradicts lint ("once per request").
Fix (applied): the listing leaves the value: `inventory(&self, CorpusListing)` (by value: a listed `Vec<FilePath>` is
moved into the entries, no copy), `factory::ignore(root, beside, skipped)`. One value per distinct (root, given files)
per call is the tip's root id; its memo lives one call, the tip's epoch. Decision 6 records it; lint must change (below).

**C3. Lint's one corpus type cannot be both adapters.** `LintUseCaseImpl` has one `Co` (lint api.txt:39), but a `Given`
request needs `factory::memory` and a disk request `factory::ignore`, two different `impl CorpusPort` types that one
closure cannot return; main hid this behind `Arc<dyn CorpusPort>` (main sdk `composition.rs:141-147`).
Fix (applied): both factories return one opaque `ryo_corpus::CorpusAdapter` (an enum of the two adapters inside). Cost: one
match per call, and calls are per file at most. Callers stay generic over `C: CorpusPort` (the fake is the other `C`).

**C4. `observe_entry` allocates twice per lookup through the contract; the overlay's directories are lost.** The bridge to
the language's `FileProject::entry(&self, &Path) -> ObservedEntryState` (language api.txt:172) must make a
`FilePath(Box<str>)` from the `&Path`, and `observe_entry` returns an `EntryObservation` with a cloned path, both on a
memo hit, where the tip's hit is `BTreeMap<PathBuf, _>::get(&Path)` (`project.rs:622`). The spike's lesson, per lookup
instead of per cell. Also, the tip answers `Directory` for a prefix of a supplied path (`project.rs:642`); main's ignore
adapter answers only an exact supplied path (main `ignore/adapter.rs:336`), so "main's signature, tip's memo" changes
findings for an overlay directory that is not on disk.
Fix (applied): `observe_entry(&self, SourcePath<'_>) -> ObservedEntryState` (borrowed in, `Copy` out); behaviour: supplied
exact -> `File`, supplied prefix -> `Directory`, then the memo, one `Mutex`ed map per corpus value shared by all workers
(the tip's lock, `project.rs:591`; a sharded map later lands inside corpus alone).

**C5. `CorpusError::Missing { path }` drops the host's text.** The tip keeps it for a missing file
(`X/check_session.rs:768`, `ReadFailed { reason: error.to_string(), missing: .. }`) and a project refusal prints it
(`replay/batch.rs:740`); report bytes would change on every benchmark that lists a deleted file.
Fix (applied): `Missing { path, reason }`, written like `Unreadable` (`cannot read `{path}`: {reason}`).

**C6. `Glob` cannot be read back and its refusal has no text.** The tip's `Glob` has `Display` and `AsRef<str>`
(sdk `types.rs:39`, `:45`) and `GlobSchemaError` its message (`schemas.rs:21`); the compile, lint's keys and Tastemaker's
messages read them. The listing has none.
Fix (applied): three `impl` lines, `[perf]`.

## Not blocking
- **N1. `MatchingFake` dropped "because one implementation needs no fake"** (api.txt NO LONGER PUBLIC), the reasoning the
  owner forbade on 27 Nov, which the same sheet uses to restore `CorpusFake`. Applied: `fixtures::fake::PathGlobsFake`
  restored (`[changed]`, main's `MatchingFake`), and decision 4 covers both.
- **N2. `select`'s empty sets.** The tip admits every path for an empty include set and none for an empty exclude set
  (`call_cache.rs:77-81`, `matches(path, empty_matches)`). Applied: stated on `select`.
- **N3. Per-file hashing and scans of given files.** Main dates a given file by hashing its bytes on every `inventory` and
  `stat` (main `ignore/adapter.rs:58`, `:262`, `:321`) and the memory adapter finds a file by a linear scan per `read` and
  `stat` (main `memory/adapter.rs:103-131`): O(given x files). Applied: the stamp is made once, when the value is made,
  and given files are indexed by path.
- **N4. Decision 5 assumed an inventory stamp for every file.** With C1, a listed file has none: the one `fstat` is checked
  against the bytes read (main reads `size + 1`, `adapter.rs:293`) and against the entry's stamp only when there is one
  (walked or `stat`ed). Applied: decision 5 restated.
- **N5. Room inside the crate (aim 3).** Both the tip and the draft read into a `Vec` and copy it into `Arc<[u8]>`
  (`X/check_session.rs:744`); reading straight into an `Arc<[u8]>` sized from the `fstat` removes one copy per file and
  would land inside corpus alone. Recorded in section 7, not drafted.
- **N6. Stale lines in section 11**: language now lists `GivenProjectInventory` (language api.txt:178); sdk api.txt:85,
  :87, :88 name corpus' `ExecutablePermission`, `Glob`, `GlobSchemaError`. Applied.

## Performance trace (live rows touching corpus)
| Row | Hot path through the fixed draft | Survives |
|---|---|---|
| 50 | one corpus value per (root, given) per call; lint groups by (value, path), one `read` per group or, for one path in several values, `stat` per member then one `read` per identity; `Arc<[u8]>` shared; given bytes by `Arc::clone` | yes; as drafted before C1/C2, identity came from a per-request stat |
| 51 | absence from `read` only; no stat in a listed inventory | yes (it did not: C1) |
| 10, 14 | keys and the warm lookup hash `FileVersion.bytes` (the cache's `KeyWriter`); one `read` per file, generic | yes, if lint reads inside the job (below) |
| selection gains (no row) | `select` over a sorted `&[FilePath]`, concrete `PathGlobs`, memo in lint | yes |
Crossings: `read` once per file version, `stat` only to group or shard, `observe_entry` per project lookup with no
allocation, `inventory` once per request, `select` once per distinct selection. Never per row or cell; never `dyn`.

## Needs other sheets
1. **inbound/lint** (api.txt:36-39, sheet.md:248, :260, :298-301): the corpus factory takes the root and the given files
   and whether the request is `Given`, returns `ryo_corpus::CorpusAdapter`, and is called once per distinct (root, given files)
   per call, not per request; `inventory(listing)` per request. Step 5 reads before the scheduler runs: that holds every
   file's bytes at once and reads on one thread, where the tip reads inside each shard's `visit`
   (`X/check_session.rs:996`) and drops the bytes after it. Read inside the worker job; a cache lookup that needs the
   bytes hashes and drops them (memory must not scale with the workspace).
2. **application/execute** (sheet.md:357): `FileVersion` has no content key (corpus decision 3); the executable bit is
   `stamp.executable`, `None` stamp only for a failed read; shard weights stat only when sharding.
3. **outbound/cache** (sheet.md 5e, "the stamp and content digest -> outbound/corpus"; api.txt:92): the digest is the
   cache's (corpus decision 3); only `Stamp` comes to corpus; `SavedStamp`, `FileObservation`, `Observations`,
   `InputScope`, `RequestInputs` go with the whole-session store (cache decision 1). `observed` has a caller only under
   cache decision 3 (a full scope hit replays cross-file answers).
4. **edges/sdk, edges/cli** (sdk sheet.md decision 3, cli api.txt:163): the closure calls `factory::ignore(root, beside,
   skipped)` or `factory::memory(files, GivenProjectInventory::default())`.
5. **outbound/scheduler** (sheet.md:302-303): corpus' `par_iter` leaves with `listed`; the only parallel code left in corpus
   is the `ignore` crate's own walk threads, which are not rayon.

## Not checked
How many `FileProject::entry` lookups dagster or the Tastemaker check makes (C4 is argued per lookup, not counted); that
main's memory adapter with `GivenProjectInventory::default()` equals the tip's `Authority::Given` on every row (read
equal for File, Directory, Unknown; `project_test.rs` not run); the stat count after the fixes (reasoned equal to the tip,
not measured).
