# cache: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.18 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.17 | the crate's build | open |

## 1. Purpose

The cache keeps what one lint run learned (each file's findings, filed under keys) so the next run replays them instead
of checking unchanged files again. It reads its store once at the start of a lint call and writes it once at the end. It
knows a record only as bytes under a key: no rule, file, finding, plan or table type crosses it, so none can be kept. It
is its own crate so that the on-disk form, the key hash and the record frame have one definition, behind one port that
inbound/lint's kept-run adapter `kept_run::factory::cached(C)` reads and keeps through. The code is the findings-only
store of branch `claude/kept-cache-findings-only` (ba657e79b, the SDK's `lint/kept.rs`, called K below) behind main's
`lint_store` port, with build 139's build-identity read; build 139's whole-session store is not carried.

## 2. Scope

| In | Out |
|---|---|
| the port `CachePort` (`read`, `keep`) and three stores: `file`, `memory`, `discard` | what a record says (finding text, slots, answer codecs): inbound/lint's |
| `Kept`, the whole store as a value: scopes under keys, least recent first; a keep writes at most the 8 most recent | which store a caller passes: the edge's (`cached(file)`, `cached(memory)`, or lint's keep-nothing `off()` for a one-call process); lint calls its kept-run port on every call and never branches on it |
| `KeyWriter`, the one way a key is made (blake3, 16 bytes) | what goes into each key: lint's (below) |
| `RecordWriter` and `RecordReader`, the one record frame (8-byte little-endian numbers, length-prefixed bytes) | listing files or reading their bytes: corpus and lint |
| the on-disk form (`.ryo_cache/findings.bin`: checksum, magic, build identity, scopes) | build 139's whole-session store (tables, plans, frontier blocks, cross-file contributions): dropped |
| `running_build()`: the running binary's identity (its build id, else blake3 of the executable), or `Unidentified` when the executable cannot be read; called once by the edge | the SDK's `bench-hooks` counter `files_evaluated`: the SDK's hooks |
| test fakes and the contract case table, test-only | the reuse between calls that a record cannot carry: the lint session's (below) |

What lint feeds `KeyWriter` (K kept.rs:333-374, :384-395; build 139 stored.rs:456): for a scope, the build identity,
each language's name and build, the request's source language, root, project search scope, given project inventory,
files and hosted rows, each rule's id, query text and module texts and its other settings, and the sorted listed file
names; for a file, the scope key, the file's name, its executable permission and the digest of its bytes.

Build 139's `Live` session reuses five things between `lint` calls (owner D4; inbound/lint/spec.md section 10). The
cache's record carries one of them: (1) the answered (file version, binding) pairs, one `KeptScope` per binding scope,
its `files` keyed by the file version's `KeptKey`, each `KeptRecord` the encoded answers. The other four stay in the
lint session beside the loaded `Programs`, because a `KeptRecord` is bytes: (2) built project populations, (3)
admissions per program and host schema, (4) interned host tables, (5) the selection memo.

## 3. Definitions

| Term | Meaning |
|---|---|
| store | where kept findings live between runs: a file, process memory, or nowhere (`discard`) |
| `Kept` | the whole store read as one value at the start of a lint call |
| scope | what one request kept: `KeptScope { whole, files }`, one record for the whole request and one per file |
| key | a 16-byte digest (`KeptKey`) of length-prefixed fields made by `KeyWriter` |
| record | framed bytes (`KeptRecord`): numbers and byte strings written by `RecordWriter`, read by `RecordReader` |
| build identity | the edge's id of the running binary; a store kept by another build reads empty |
| warm rerun | a lint run over unchanged files with a kept store |
| one edit | a lint run after one file changed |
| K | the findings-only kept store at ba657e79b, the source of the file adapter and the record codecs |
| `Instruments` | the measuring adapter every factory takes (domain/measure); `InstrumentsOff` in the product and gate images |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M26, M28, M29, M30 | mechanisms kept from build 139 and K (mechanisms.md), named in section 8 |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | blake3 =1.8.6, object =0.37.3, thiserror =2.0.20 | inbound/lint's `kept_run::factory::cached(C)`, the only caller of `read` and `keep`; edges/sdk composes `memory` or `file` into it and calls `running_build`; `discard` is the tests' null store (section 9) | lint call (one `read`, one `keep`) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None. The cache offers no use case; its one port, `CachePort`, is what lint's kept-run adapter `cached(C)` holds.

### 5.2 Ports (what the crate needs or implements)

```rust
/// The store lint's kept-run adapter `cached(C)` reads at the start of a lint call and writes at the end; declared
/// here (`ryo_cache::outbound::cache::interface::CachePort`) so every store implements one interface.
pub trait CachePort: Send + Sync {
    /// Answers the whole store as a value. Nothing kept, another build's or a damaged store reads empty; fails with
    /// `Unreadable` only for a directory that exists and cannot be read. Called once per lint call.
    fn read(&self) -> Result<Kept, CacheError>;
    /// Writes the 8 most recent scopes atomically, on disk before it returns; an encoding whose checksum equals the
    /// one on disk writes nothing (K kept.rs:714). Fails with `Unwritable`. Called once per lint call, at the end.
    fn keep(&self, kept: &Kept) -> Result<(), CacheError>;
}
/// Forwards both calls, so a `Box<dyn CachePort>` is itself a `CachePort` (the contract table runs every store so).
impl<C: CachePort + ?Sized> CachePort for Box<C> {}

/// The whole store as one value: scopes under keys, least recent first (K's `Store { scopes }`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept { /* private */ }
impl Kept {
    /// Answers whether the last run kept this request's scope. Never fails. Called once per request.
    pub fn find(&self, key: &KeptKey) -> ScopeLookup<'_>;
    /// Stores a request's scope as the most recent; evicts nothing (a keep writes the 8 most recent). Called once per
    /// request that ran.
    pub fn put(&mut self, key: KeptKey, scope: KeptScope);
}
/// What `find` answers; an enum, never an `Option`.
#[derive(Debug, PartialEq, Eq)]
pub enum ScopeLookup<'k> {
    /// The scope the last run kept under this key.
    Found(&'k KeptScope),
    /// Nothing kept under this key.
    Missing,
}
/// What one request kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptScope {
    /// The record for the whole request (the cross-file rules' answers).
    pub whole: KeptRecord,
    /// One record per file, under the file's key.
    pub files: BTreeMap<KeptKey, KeptRecord>,
}
/// A 16-byte key made by `KeyWriter`; a map key in lint and in `KeptScope.files`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptKey(pub [u8; 16]);
/// Framed bytes; what they say is lint's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptRecord(pub Box<[u8]>);

/// The one way a key is made (blake3 over length-prefixed fields), so lint never hashes on its own.
#[derive(Default)]
pub struct KeyWriter { /* private: the blake3 hasher */ }
impl KeyWriter {
    /// Starts an empty key.
    pub fn new() -> KeyWriter;
    /// Adds one field, its length then its bytes, so field boundaries change the key.
    pub fn field(&mut self, bytes: KeyField<'_>);
    /// Answers the first 16 bytes of the digest.
    pub fn key(self) -> KeptKey;
}
/// The one way a record is written, so the frame has one definition.
#[derive(Default)]
pub struct RecordWriter { /* private: the bytes written */ }
impl RecordWriter {
    /// Starts an empty record.
    pub fn new() -> RecordWriter;
    /// Appends a number: 8 bytes, little-endian (K kept.rs:482-484).
    pub fn number(&mut self, n: RecordNumber);
    /// Appends a byte string: its length as a number, then its bytes (K kept.rs:485-488).
    pub fn bytes(&mut self, b: RecordBytes<'_>);
    /// Answers the finished record.
    pub fn record(self) -> KeptRecord;
}
/// The one way a record is read, field by field, in the order written.
impl<'r> RecordReader<'r> {
    /// Starts reading a record.
    pub fn new(record: &'r KeptRecord) -> RecordReader<'r>;
    /// Reads the next number (8 bytes, little-endian, K kept.rs:528-532); fails with `RecordTruncated` past the end
    /// (lint then treats the scope as `Missing`).
    pub fn number(&mut self) -> Result<RecordNumber, RecordTruncated>;
    /// Reads the next byte string in place (a number, then that many bytes, K kept.rs:538-542); fails with
    /// `RecordTruncated` past the end.
    pub fn bytes(&mut self) -> Result<RecordBytes<'r>, RecordTruncated>;
}

/// Why the store could not be read or written; printed through `thiserror` with main's texts (errors.rs:4-16).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CacheError {
    /// A directory that exists could not be read.
    #[error("cannot read the store in `{}`: {}", directory.0, reason.0)]
    Unreadable {
        /// The store's directory.
        directory: CacheDirectory,
        /// What failed.
        reason: CacheFailure,
    },
    /// The store could not be written.
    #[error("cannot write the store in `{}`: {}", directory.0, reason.0)]
    Unwritable {
        /// The store's directory.
        directory: CacheDirectory,
        /// What failed.
        reason: CacheFailure,
    },
    /// The running build could not be identified (its executable could not be found, opened or read).
    #[error("{}", reason.0)]
    Unidentified {
        /// What failed: build 139's error text.
        reason: CacheFailure,
    },
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// Builds the findings-file store at a location (`.ryo_cache/findings.bin`); only an edge calls it, once.
pub fn file<I: Instruments>(at: CacheLocation, instruments: I) -> impl CachePort;
/// Builds an in-process store: reuse within one process (the SDK's `cache::memory()`).
pub fn memory<I: Instruments>(instruments: I) -> impl CachePort;
/// Builds the tests' null store: reads empty, writes nothing.
pub fn discard<I: Instruments>(instruments: I) -> impl CachePort;
/// Answers the running binary's identity: its build id read through `object`, else blake3 of the executable, as hex
/// text (build 139's read, stored.rs:446-454); `Unidentified` when the executable cannot be found, opened or read
/// (build 139's `?`). The edge calls it once and hands the identity to `file`.
pub fn running_build() -> Result<BuildIdentity, CacheError>;
/// Where the file store lives and which build may read it.
pub struct CacheLocation {
    /// The store's directory.
    pub directory: CacheDirectory,
    /// The running build's identity; a store kept by another build reads empty.
    pub build: BuildIdentity,
}
```

### 5.4 Key types

```rust
/// One key field's bytes.
pub struct KeyField<'a>(pub &'a [u8]);
/// One record field's bytes.
pub struct RecordBytes<'a>(pub &'a [u8]);
/// One record field's number.
pub struct RecordNumber(pub u64);
/// A record read past its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordTruncated;
/// The store's directory, named so no field is a bare string.
pub struct CacheDirectory(pub Box<str>);
/// The text of a cache failure.
pub struct CacheFailure(pub Box<str>);
/// The running binary's identity, made by `running_build` (its build id, else blake3 of the executable).
pub struct BuildIdentity(pub Box<str>);
/// The crate's measuring points; each converts to its stable name (`cache.<name>`).
pub enum CachePoint {
    /// `cache.read`: one `read`.
    Read,
    /// `cache.read.io`: the file read.
    ReadIo,
    /// `cache.read.decode`: decoding the on-disk form.
    ReadDecode,
    /// `cache.keep`: one `keep`.
    Keep,
    /// `cache.keep.encode`: encoding the on-disk form.
    KeepEncode,
    /// `cache.keep.io`: the temp file, fsync and rename.
    KeepIo,
}
/// Turns a point into the name the measuring adapter records.
impl From<CachePoint> for PointName;
```

Not public: the three adapters (`CacheFileAdapter`, `CacheMemoryAdapter`, `CacheDiscardAdapter`, `pub(crate)`), the
record format `Records` and `RecordsService` (crate-internal), `Kept::recent` and `SCOPES` (crate-visible), every
fixture (`#[cfg(test)]`). There is no `keeps` method and no `CacheKeeping` type (flag F4): lint never asks whether the
cache keeps. No public line returns or holds an `Option`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CACHE-1 | A lint call MUST touch the store exactly twice: one `read` at the start and one `keep` at the end. | test `a_lint_call_reads_once_and_keeps_once` (inbound/lint) |
| REQ-CACHE-2 | `discard`, the tests' null store, MUST read empty and write nothing. | tests `succeeds` (discard adapter), `discard_reads_empty_after_a_keep` |
| REQ-CACHE-3 | A missing, damaged or other-build store MUST read as empty, never as old findings. | tests `a_store_nothing_was_kept_in_is_empty`, `a_damaged_store_answers_as_if_there_were_none`, `another_builds_store_reads_empty` |
| REQ-CACHE-4 | A keep MUST be all or nothing and on disk before it returns, and an unchanged rerun MUST write nothing. | tests `a_keep_is_atomic`, `keeping_the_snapshot_just_read_writes_nothing`, `a_lint_leaves_what_the_cache_keeps_on_disk_before_it_returns` |
| REQ-CACHE-5 | The cache MUST know only bytes under keys: no rule, file, finding, plan or table type MUST cross it. | listing check `listing: only bytes under keys`; test `the_store_holds_the_findings_and_no_session` |

## 7. Behaviour

```gherkin
Feature: the store, read once and kept once

  Scenario: nothing kept reads empty
    Given a fresh store from file, memory or discard
    When read is called
    Then it answers an empty Kept

  Scenario: what was kept is what is read
    Given a store that kept a Kept value
    When read is called
    Then every scope and record reads back byte for byte

  Scenario: the last keep stands
    Given two keeps on one store
    When read is called
    Then it answers the second

  Scenario: a damaged store
    Given a findings file with a bad checksum or magic
    When read is called
    Then it answers an empty Kept, not an error

  Scenario: another build's store
    Given a store kept under one BuildIdentity
    When a file store with another BuildIdentity reads it
    Then it answers an empty Kept

  Scenario: an unreadable directory
    Given a directory that exists and cannot be read
    When read is called on the file store
    Then it answers CacheError::Unreadable naming the CacheDirectory

  Scenario: the scope limit
    Given a Kept holding 9 scopes after 9 puts
    When keep is called and the store is read
    Then the 8 most recent scopes are found and the first is missing

  Scenario: an atomic keep
    Given a keep interrupted before its rename
    When the store is read
    Then it answers the previous store whole

  Scenario: an unchanged keep writes nothing
    Given the Kept value just read from a file store
    When keep is called with it
    Then no file is written, because the checksum on disk equals the new one

  Scenario: discard
    Given the discard store after a keep
    When read is called
    Then it answers an empty Kept

  Scenario: the running build
    Given one binary
    When running_build is called twice
    Then both answers are Ok with the same non-empty BuildIdentity

  Scenario: the boxed form
    Given each store as Box<dyn CachePort>
    When the contract case table runs
    Then every case passes

Feature: keys and records

  Scenario: field boundaries make different keys
    Given two field lists with the same bytes split at different boundaries
    When KeyWriter makes a key from each
    Then the two keys differ

  Scenario: a record reads back field by field
    Given a record written with numbers and bytes in order
    When RecordReader reads it
    Then each field comes back in order

  Scenario: a truncated record
    Given a record cut short
    When RecordReader reads past its end
    Then it answers RecordTruncated, and lint treats the scope as Missing

  Scenario: find and put
    Given a Kept value
    When put stores a scope and find looks it up
    Then find answers Found for that key and Missing for any other

Feature: replay through lint

  Scenario: an unchanged rerun
    Given a kept store from a cold run
    When lint runs again over unchanged files
    Then no file is evaluated and every rule's last answers replay, the cross-file rules too

  Scenario: one edit
    Given a kept store
    When one file is edited and lint runs
    Then that one file is evaluated and every cross-file rule reruns

Feature: allocation and points

  Scenario: allocations by scope
    Given dhat's allocator in the test binary
    When read and keep run over N and 4N records
    Then the allocation count grows by scope, not by finding field

  Scenario: every point entered and left
    Given the stores built with RecordingInstruments
    When the crate's fixture work runs
    Then every CachePoint is entered and every enter is left
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 2: the store holds findings only (no plan, table or frontier block crosses) | `KeptRecord` bytes; `file/schemas.rs` | no public signature names a rule, file, finding, plan or table type |
| perf row 10: one key per distinct rule text (the +600 M instructions of per-request hashing gone); a one-call process makes no key (lint's `off()`) | `KeyWriter` (`#[inline]`); `off()` is lint's | `KeyWriter::field(KeyField)`, `key()` |
| perf row 14: read once, look-ups before any program is prepared; an unchanged keep writes nothing; a full scope hit replays the cross-file rules | `CacheFileAdapter::read`/`keep` (checksum compare, K kept.rs:714); `KeptScope.whole` | `CachePort::read`, `keep(&Kept)`, `Kept::find -> ScopeLookup`, `KeptScope.whole` |
| perf row 53: K, the findings-only kept store, behind the port | the whole crate | the port and the record codecs |

| Mechanism it must not change | Why |
|---|---|
| M26: findings only are kept, no stamp shortcut | the store-size cells (Django 305 MB to 2.6 MB) |
| M28: an unchanged rerun replays every rule's last answers, the cross-file ones too | the warm-rerun cells |
| M29: the build identity is made once: the edge calls `running_build()` and hands it to `file` | one build never replays another's findings |
| M30: no hash in a corpus read; only a keeping run's `KeyWriter` hashes every listed file's bytes, as K | perf row 10 |

| Gate cell it answers for (one worker; b139 / NF) | Build 139 | Pass rule |
|---|---|---|
| warm rerun | Django 85.8 ms / 6.67%; pandas 77.5 / 28.35%; fastapi 33.9 / 21.43%; dagster 225.2 / 8.98%; hono 7.0 / 12.61%; vite 14.0 / 5.67%; ripgrep 4.9 / 10.20%; clap 5.6 / 4.33% | `median(new) <= median(b139) x (1 + NF)` |
| one edit | Django 2,313.2 ms / 6.05%; pandas 2,524.6 / 9.25%; fastapi 835.8 / 1.77%; dagster 5,384.0 / 5.16%; hono 55.9 / 25.57%; vite 70.2 / 8.94%; ripgrep 58.7 / 25.49%; clap 55.4 / 13.63% | same rule |
| store size | Django 304,275,484 B / 21,172 B; pandas 389,562,656 / 257; fastapi 58,810,561 / 328; dagster 576,177,274 / 119,097; hono 85,407 / 0; vite 298,822 / 0; ripgrep 35,989 / 0; clap 50,900 / 0 | same rule |
| instructions in `ryo_cache` (G1) | fastapi, dagster | +0.2% or less (below 1% of the total it is judged inside the total) |
| program total instructions (G1) | fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| allocator calls (G3) | fastapi, dagster | +0.5% or less |
| warm and one-edit outputs | the cold run | equal on every run |

| Expected improvement | Expected |
|---|---|
| store Django / pandas / fastapi | 305 MB to 2.6 MB / 390 MB to 2.7 MB / 59 MB to 0.84 MB |
| one edit Django / pandas / fastapi | 2,313.2 ms (nf139) to 475 ms (K) / 389 ms / 301 ms |
| warm fastapi / pandas | 23 ms / 51 ms (-32.1% and -34.2% against floors 21.43% and 28.35%) |
| warm Django | at build 139 within its floor (K 87 ms, +1.35% against 85.8 ms, NF 6.67%) |
| dagster warm / one edit / store | below build 139 / about 1.8 s / a few MB; not measured on K |
| hono, vite, ripgrep, clap one edit | below build 139 (K keeps no session); not measured |
| hono, vite, ripgrep, clap warm rerun | at build 139 within the floor (7.0 / 14.0 / 4.9 / 5.6 ms); a risk: K's warm figures on TypeScript and Rust are a session note, not measured cells (section 11) |

There is no per-step point, so no landing-gate line. The Tastemaker kept store (2,482,937 B) is gate-outcome.md's
cell; no line here waives it (owner D4).

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::file` | `CacheLocation` (the directory and the `running_build()` identity), `I: Instruments` | edges/sdk `ryo::linter::cache::at(path)`, as `cached(file(..))`: where build 139 passes `Cache::At(dir)` (Tastemaker's check, the warm and one-edit images) |
| `factory::memory` | `I: Instruments` | edges/sdk `ryo::linter::cache::memory()`, as `cached(memory(..))`: where build 139 passes `Cache::None` on a linter that can be called again (the SDK's `Linter`, Tastemaker's dry run, the image that replays the check); tests |
| `factory::discard` | `I: Instruments` | tests only (the null `CachePort`); a one-call process composes lint's `off()` |
| `factory::running_build` | nothing | edges/sdk `cache::at`, once per `at`; `cache::at` returns its `Err` (L79) |

`I` is generic, never `dyn`. inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`: it
holds the store as `C: CachePort + 'static` and asks it on every call, never a branch on which store it holds; lint
holds that adapter as `Arc<dyn KeptRunPort>`, crossed once per lint call.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| the build identity | `BuildIdentity` in `CacheLocation`; the file adapter never reads the executable (only `running_build`, when the edge calls it) |
| a clock, allocator counter or tracing span; a measuring adapter | `I: Instruments` through the factory |
| a store, scheduler or another crate's service; a walk of the tree | none needed |
| a global or static | the memory adapter's state lives in its own `Arc<Mutex<Kept>>` |

| No flags: build 139, main or K switch | Replaced by |
|---|---|
| F4 (main): `CachePort::keeps` / `StoreKeeping` (lint asked and branched) | removed; lint is handed a kept-run adapter (`kept_run::factory::off()` or `cached(C)` over this crate's port) and asks it on every call |
| F5 (build 139): the SDK's `Cache { None, At(PathBuf) }` enum | the SDK's `cache::off()`, `cache::memory()` and `cache::at(path)`, the last two composing `memory` and `file` |
| K: `Cache::Session` under `bench-hooks` | dropped (decision 1): one store |
| F1 (K): the `bench-hooks` counter `files_evaluated` | stays with the SDK's hooks |

The crate has no cargo feature.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `cache.read` (`Read`) | `CachePort::read`; outcomes found / empty / unreadable | yes |
| `cache.read.io` (`ReadIo`) | the file read | no |
| `cache.read.decode` (`ReadDecode`) | decoding the on-disk form | yes |
| `cache.keep` (`Keep`) | `CachePort::keep`; outcomes written / unchanged / unwritable | yes |
| `cache.keep.encode` (`KeepEncode`) | encoding the on-disk form | yes |
| `cache.keep.io` (`KeepIo`) | the temp file, fsync and rename | no |

Places with deliberately no point (per element): `Kept::find`, `Kept::put`, `KeyWriter::field` and `key`,
`RecordWriter::number`/`bytes`, `RecordReader::number`/`bytes`. The record format (`Records`) stays private: every call
on it is per row or element.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | build 139's whole-session store (290 MB on Django) | dropped: one store, 2,949 lines gone | Accepted | one store; findings only |
| 2 | who makes the build identity | `factory::running_build()`, build 139's read: the binary's build id (blake3 of the binary only if a host strips the id); the edge calls it once and hands it to `file` (ledger L57) | Accepted | one build never replays another's findings |
| 3 | on an unchanged rerun, replay the cross-file rules too | yes, with a test that editing any one file reruns them all | Accepted | the small store reran them every time (87 ms against 32 ms on Django) |
| 4 | what a record is | plain bytes the cache frames; lint decides what they say; a test that the store holds findings and nothing else | Accepted | the cache knows only bytes under keys |
| 5 | keep a file's cross-file contribution | no; one edit on Django no worse than build 139's nf139 2,313.2 ms beyond its noise floor (K measured 475 ms; the stage-3 bar is 177 ms) | Made | keeping them breaks the 2.48 MB size bar; mechanisms.md M26 |
| 6 | the warm and one-edit runs on the small store plus decision 3 | Django warm rerun and one edit no worse than build 139's nf139 85.8 ms and 2,313.2 ms (one worker, window-warm.py) beyond their noise floor, build 139 re-measured in the same window | Measured | a gate check, not a choice |
| 7 | the dropped store's tests | they go with it, eleven, the old store's stamp test among them (the small store hashes every file and keeps no stamp) | Accepted | they test a store that is not built |
| 8 | where the cache's calls are declared, and who calls them | the cache declares one port, `CachePort` (`read`, `keep`); inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`; the product composes `memory` or `file` into it; `discard` is the tests' null store (section 9). One path: lint asks its kept-run port on every call and never branches on the store | Accepted | owner (D4): "cache was one of our crates and concepts" / "we've worked hard to avoid ... many paths and just hve a single one"; the callers named are the PM's application |
| 9 | the key maker and the record writer and reader | public: checklist A2 counts the one builder and reader of a reachable type as reachable | Accepted | otherwise lint hashes and frames on its own: the frame defined twice |
| 10 | how a keep knows the store is unchanged | as K: `keep` reads the file on disk and writes nothing when its first 32 bytes equal the new encoding's checksum (kept.rs:714); `Kept` holds no checksum | Made | a reading of the code: K's way; a keep after another run's keep writes, so the last keep stands |
| 11 | the record frame | as K: a number is 8 bytes little-endian, a byte string its length as a number then its bytes (kept.rs:482-488, :528-542); K's one-byte tags are lint's, written as numbers | Made | a reading of the code: one frame, K's |
| 12 | where the scope limit is applied | at `keep`, as K drains before publish (kept.rs:184-186): `put` evicts nothing; both adapters keep what `Kept::recent` yields (the last 8); `SCOPES` is `Kept`'s | Made | a reading of the code: a look-up after nine puts in one call still finds the first |
| 13 | the on-disk form | this crate's: checksum, magic, the build as length-prefixed text, then each scope's key, `whole` and files as length-prefixed records, least recent first (moves.tsv, schemas.rs row); not K's bytes | Made | structure: decision 4 makes records bytes, so K's inline answer fields are lint's record contents |
| 14 | `Kept`'s derives | Clone, Debug, Default, PartialEq, Eq (ledger L45, with `Default` so a fake outside the crate answers an empty store) | Made | structure: the memory adapter and lint's `cached` clone it; tests compare it |
| 15 | when a build that cannot be identified is answered | `running_build() -> Result<BuildIdentity, CacheError>` with `CacheError::Unidentified { reason }`, build 139's text, no panic and no fallback identity; the edge composes the store, so the SDK's `cache::at` returns the `Result` and the failure is answered at composition, before the first `lint`. The moment moves: build 139 answers it inside the first lint call (sdk session/entry.rs:297); here it is answered where the store is composed (ledger L79) | Made | structure: who composes the store |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| dagster warm, one edit and store size on K | integrator (gate window) | not measured on K |
| hono, vite, ripgrep, clap one edit on K | integrator (gate window) | not measured |
| hono, vite, ripgrep, clap warm rerun (b139 7.0 / 14.0 / 4.9 / 5.6 ms) | integrator (gate window) | K's TypeScript and Rust warm figures are a session note, not a gate cell; gate-outcome.md: K not measured on TypeScript |
| 5e10c3cbd's store (0.69 MB Django) and one edit (154 ms) | none | best measured, not restored: they replayed cross-file findings (decision 5) |
