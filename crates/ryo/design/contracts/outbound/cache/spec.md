# cache: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.18 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.17 | the crate's build | open |

## 1. Purpose

The cache keeps what one lint run learned (each file's findings, filed under keys) so the next run replays them instead
of checking unchanged files again. After linking runnable slots, a keeping call reads once and publishes completed
changes before returning.
It
knows a record only as bytes under a key: no rule, file, finding, plan or table type crosses it, so none can be kept. It
is its own crate so that the on-disk form, the key hash and the record frame have one definition, behind one port that
inbound/lint's kept-run adapter `kept_run::factory::cached(C)` reads and keeps through. The code is the findings-only
store of branch `claude/kept-cache-findings-only` (ba657e79b, the SDK's `lint/kept.rs`, called K below) behind main's
`lint_store` port, with build 139's build-identity read; build 139's whole-session store is not carried.

## 2. Scope

| In | Out |
|---|---|
| the port `CachePort` (`read`, `keep`) and three stores: `file`, `memory`, `discard` | what a record says (finding text, slots, answer codecs): inbound/lint's |
| `Kept`, the whole store as a value: scopes under keys, least recent first; a keep writes at most the 8 most recent | which store a caller passes: the edge's (`cached(file)`, `cached(memory)`, or lint's keep-nothing `off()` for a one-call process); lint calls its kept-run port on each successfully linked runnable batch and never branches on it |
| `KeyWriter`, the one way a key is made (blake3, 16 bytes) | what goes into each key: lint's (below) |
| `RecordWriter` and `RecordReader`, the one record frame (8-byte little-endian numbers, length-prefixed bytes) | listing files or reading their bytes: corpus and lint |
| the on-disk form (`.ryo_cache/findings.bin`: checksum, magic, build identity, scopes) | build 139's whole-session store (tables, plans, frontier blocks, cross-file contributions): dropped |
| `running_build()`: the running binary's identity (blake3 of its build id, else blake3 of the executable), or `Unidentified` when the executable cannot be read; called once by the edge | the SDK's `bench-hooks` counter `files_evaluated`: the SDK's injected evaluation counter |
| private cache adapter tests and local test doubles | the reuse between calls that a record cannot carry: the lint session's (below) |

The disk header validates the build namespace. Memory belongs to one composed instance. Only the keeping adapter hashes.
Lint supplies deferred file-key and completed-change producers. Only cached invokes them. Decode findings once before
publication, use the original read versions, publish before returning. Off invokes neither producer. Cached saves the
scope key by call-local slot even on a miss, asks for a file key only when the retained scope has files, and joins each
completed change to its saved key. The storage port receives the completed Kept.
Frame each registered language's name, build and exact parser configuration in registration order.
Use catalog.identity() in a temporary map. Compute the content digest of ordered framed (name, document id, text)
triples once per retained catalog backing. Frame that digest after every rule's root id and text, including repeats.
With fixed rules and unequal A and B content, A/B/A differs from A/B/B. Equal content across backings encodes
identically. Persistent keys contain only content.
Frame all variable-length fields with their lengths. Include source language, root, authority, inventory, supplied
inputs, hosted rows, sorted listed names and each rule's id, observations, applicability, parameters and filters.
For retained replay, cache::at_with receives the namespace selected from the replay index evidence. Scope framing
still covers normal request evidence. Revalidate original consulted content digests or absences and separate entry
kinds before publication and on replay.
Within that scope a file key frames path, full native disk mode and content digest. Hash each listed version once and
retain its bytes until replay is decided. A stamp never skips verification.

Request snapshots live in CachePort. Six forms of live reuse belong to the lint session on its owner thread:
(1) completed open answers by source version, project environment and canonical binding, independently of request;
(2) closed populations by authority, inventory, selected relations and dependency evidence; (3) admissions by host
schema and program; (4) interned host tables; (5) the selection memo; (6) screen requirements beside each loaded
Programs.
A then A+B reuses A's matching open pairs. Closed answers require the complete request proof.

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
| `Instruments` | the measuring adapter every factory takes (domain/measure); plain constructors inject InstrumentsOff; metered images inject their recording kit |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M26, M28, M29, M30 | mechanisms kept from build 139 and K (mechanisms.md), named in section 8 |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| measure | tempfile =3.27.0, blake3 =1.8.6, object =0.37.3, thiserror =2.0.20 | inbound/lint's `kept_run::factory::cached(C)`, the only caller of `read` and `keep`; edges/sdk composes `memory` or `file` into it and calls `running_build`; `discard` is the tests' null store (section 9) | linked runnable keeping batch (one read; one keep for completed changes) |

## 5. Contract

### 5.1 Use cases (what the crate offers)

None. The cache offers no use case; its one port, `CachePort`, is what lint's kept-run adapter `cached(C)` holds.

### 5.2 Ports (what the crate needs or implements)

```rust
/// The store lint's kept-run adapter `cached(C)` reads after linking at the start of a lint call and writes at the end; declared
/// here (`ryo_cache::outbound::cache::interface::CachePort`) so every store implements one interface.
pub trait CachePort: Send + Sync {
    /// Reads an owned snapshot; missing findings in a usable directory, damage or another build answers empty.
    /// Link readers before opening, then admit. An identity, directory or lock failure refuses only runnable slots.
    fn read(&self) -> Result<Kept, CacheError>;
    /// Merges changed scopes in call order under the publication lock, retaining the eight most recent.
    /// On a changed file, success follows atomic replacement and directory sync. Identical encoding needs no write.
    /// Before replacement an error preserves the previous file. After replacement a directory sync error leaves the
    /// complete new file visible with unknown crash durability. Both return Unwritable.
    fn keep(&self, updates: &Kept) -> Result<(), CacheError>;
}
/// Forwards both calls, so a `Box<dyn CachePort>` is itself a `CachePort` (the contract table runs every store so).
impl<C: CachePort + ?Sized> CachePort for Box<C> {
    /// Delegates the snapshot read to the boxed store.
    fn read(&self) -> Result<Kept, CacheError> { (**self).read() }
    /// Delegates the completed round's updates to the same store.
    fn keep(&self, updates: &Kept) -> Result<(), CacheError> { (**self).keep(updates) }
}

/// The whole store as one value: scopes under keys, least recent first (K's `Store { scopes }`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept { /* private */ }
/// Exposes lookup, ordered iteration and publication to every retaining adapter.
impl Kept {
    /// Answers whether the last run kept this request's scope. Never fails. Called once per request.
    pub fn find(&self, key: &KeptKey) -> ScopeLookup<'_>;
    /// Stores a request's scope as the most recent; evicts nothing (a keep writes the 8 most recent). Called once per
    /// request that ran.
    pub fn put(&mut self, key: KeptKey, scope: KeptScope);
    /// Lends every key and scope oldest first so persistence preserves order.
    pub fn recent(&self) -> impl Iterator<Item = RecentScope<'_>>;
    /// Applies all changes in order, replacing equal keys, then trims the merged snapshot to eight.
    pub fn merge(&mut self, changes: &Kept);
}
/// One borrowed entry a retaining store can serialize without copying its contents.
pub struct RecentScope<'a> {
    /// Identifies the scope being serialized.
    pub key: &'a KeptKey,
    /// Lends the scope and its records in the owning snapshot.
    pub scope: &'a KeptScope,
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
pub struct KeptKey([u8; 16]);
/// Framed bytes; what they say is lint's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptRecord(Box<[u8]>);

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
    /// Writes the one-byte discriminant supplied by the payload codec.
    pub fn tag(&mut self, tag: RecordTag);
    /// Appends a byte string: its length as a number, then its bytes (K kept.rs:485-488).
    pub fn bytes(&mut self, b: RecordBytes<'_>);
    /// Answers the finished record.
    pub fn record(self) -> KeptRecord;
}
/// The one way a record is read, field by field, in the order written.
pub struct RecordReader<'r> { /* private borrowed cursor */ }
/// Decodes fields without allocating or copying their payload.
impl<'r> RecordReader<'r> {
    /// Reads exactly one discriminant byte or reports truncation.
    pub fn tag(&mut self) -> Result<RecordTag, RecordTruncated>;
    /// Borrows the record for the lifetime of its decoded slices.
    pub fn new(record: &'r KeptRecord) -> RecordReader<'r>;
    /// Reads the next number (8 bytes, little-endian, K kept.rs:528-532); fails with `RecordTruncated` past the end
    /// (lint then treats the scope as `Missing`).
    pub fn number(&mut self) -> Result<RecordNumber, RecordTruncated>;
    /// Reads the next byte string in place (a number, then that many bytes, K kept.rs:538-542); fails with
    /// `RecordTruncated` past the end.
    pub fn bytes(&mut self) -> Result<RecordBytes<'r>, RecordTruncated>;
}

/// Why the store could not be read or written; displays only its underlying reason, preserving the diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CacheError {
    /// The native location could not be created, opened or locked.
    #[error("{}", reason.as_ref())]
    Unreadable {
        /// The store's directory.
        directory: CacheDirectory,
        /// What failed.
        reason: CacheFailure,
    },
    /// Writing, replacing or syncing the file store failed.
    #[error("{}", reason.as_ref())]
    Unwritable {
        /// The store's directory.
        directory: CacheDirectory,
        /// What failed.
        reason: CacheFailure,
    },
    /// The running build could not be identified (its executable could not be found, opened or read).
    #[error("{}", reason.as_ref())]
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
    pub build: Result<BuildIdentity, CacheError>,
}
```

### 5.4 Key types

KeptKey owns a 16-byte digest, KeptRecord owns boxed bytes, and CacheFailure and BuildIdentity own boxed text.
Omit the retired trait impls for public wrappers. The private codec reads their fields directly.
Lint lends the catalog digest through KeptKey::field. The file codec checks raw key width and owns decoded bytes.
External callers frame records through RecordWriter and RecordReader. BuildIdentity and CacheFailure accept String.

```rust
/// One key field's bytes.
pub struct KeyField<'a>(&'a [u8]);
/// One record field's bytes.
pub struct RecordBytes<'a>(&'a [u8]);
/// One record field's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecordNumber(u64);
/// One discriminant byte preserves compact answer frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordTag(u8);
/// Constructs the named RecordTag without changing its representation.
impl From<u8> for RecordTag;
/// Recovers its scalar value for the payload codec.
impl From<RecordTag> for u8;
/// Constructs the named RecordNumber without changing its representation.
impl From<u64> for RecordNumber;
/// Recovers its scalar value for the payload codec.
impl From<RecordNumber> for u64;
/// Borrows the input bytes for a RecordBytes.
impl<'a> From<&'a [u8]> for RecordBytes<'a>;
/// Exposes the borrowed bytes without allocation.
impl AsRef<[u8]> for RecordBytes<'_>;
/// Borrows the input bytes for a KeyField.
impl<'a> From<&'a [u8]> for KeyField<'a>;
/// A record read past its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordTruncated;
/// The store's directory, named so no field is a bare string.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CacheDirectory(pub std::path::PathBuf);
/// The text of a cache failure.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CacheFailure(Box<str>);
/// The running binary's identity, made by `running_build` (blake3 of its build id, else blake3 of the executable).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BuildIdentity(Box<str>);
/// The crate's measuring points; each converts to its stable name (`cache.<name>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CachePoint {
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
record format `Records` and `RecordsService` (crate-internal), `SCOPES` (crate-visible), every
local mock (`#[cfg(test)]`). There is no `keeps` method and no `CacheKeeping` type (flag F4): lint never asks whether the
cache keeps. No public line returns or holds an `Option`.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CACHE-1 | A retaining adapter MUST return an owned snapshot and merge changed scopes into the latest store before keep returns. | cache test `a_run_keeps_against_the_store_it_read_whatever_another_run_kept_after` |
| REQ-CACHE-2 | `discard`, the tests' null store, MUST read empty and write nothing. | tests `succeeds` (discard adapter), `discard_reads_empty_after_a_keep` |
| REQ-CACHE-3 | A missing, damaged or other-build store MUST read as empty, never as old findings. | tests `a_store_nothing_was_kept_in_is_empty`, `a_damaged_store_answers_as_if_there_were_none`, `another_builds_store_reads_empty` |
| REQ-CACHE-4 | File replacement MUST be atomic. A changed keep MUST sync file and directory before reporting success. A failure before replacement leaves the previous file intact. If directory sync fails after replacement, the complete new file is visible and its crash durability is unknown. An unchanged rerun MUST write nothing. | tests `a_keep_is_atomic`, `keeping_the_snapshot_just_read_writes_nothing`, `refuses` (file adapter) |
| REQ-CACHE-5 | The cache MUST know only bytes under keys: no rule, file, finding, plan or table type MUST cross it. | listing check `listing: only bytes under keys`; cache file schema round-trip `succeeds` |

## 7. Behaviour

```gherkin
Feature: snapshot reads and publication of completed updates

  Scenario: nothing kept reads empty
    Given a fresh store from file, memory or discard
    When read is called
    Then it answers an empty Kept

  Scenario: what was kept is what is read
    Given a retaining store that kept a Kept value
    When read is called
    Then every scope and record reads back byte for byte

  Scenario: the last keep stands
    Given two updates to one key in a retaining store
    When read is called
    Then that key contains the second update and other scopes survive

  Scenario: a damaged store
    Given a findings file with a bad checksum or magic
    When read is called
    Then it answers an empty Kept, not an error

  Scenario: another build's store
    Given a store kept under one BuildIdentity
    When a file store with another BuildIdentity reads it
    Then it answers an empty Kept

  Scenario: an unreadable directory
    Given a regular file as the directory, an uncreatable parent, or an unreadable directory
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

  Scenario: directory sync fails after replacement
    Given the complete new file has replaced the previous file
    When directory sync fails
    Then keep returns Unwritable and readers see the complete new file
    And its crash durability is unknown

  Scenario: an unchanged keep writes nothing
    Given the Kept value just read from a file store
    When keep is called with it
    Then no file is written, because header and body equal the complete valid encoding

  Scenario: discard
    Given the discard store after a keep
    When read is called
    Then it answers an empty Kept

  Scenario: the running build
    Given one binary
    When running_build is called twice
    Then both answers are Ok with the same non-empty BuildIdentity

  Scenario: boxed stores run their applicable cases
    Given each store as Box<dyn CachePort>
    When the private cache adapter tests exercise the same operations through Box
    Then each passes fresh-empty; retaining stores pass update and eviction, discard stays empty, file passes I/O cases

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
    Then it answers RecordTruncated

  Scenario: find and put
    Given a Kept value
    When put stores a scope and find looks it up
    Then find answers Found for that key and Missing for any other

Feature: allocation and points

  Scenario: allocations by scope
    Given dhat's allocator in the test binary
    When read and keep run over N and 4N records
    Then A(4N) <= A(0) + 4 * (A(N) - A(0)) for fixed scopes and equal-size records
    And at fixed record count and payload length decoding more fields allocates zero additional blocks

  Scenario: every point entered and left
    Given the stores built with a private local Instruments mock
    When public factories exercise a nonempty file write and read with the recorder
    Then every CachePoint is entered and every enter is left
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 2: the store holds findings only (no plan, table or frontier block crosses) | `KeptRecord` bytes; `file/schemas.rs` | no public signature names a rule, file, finding, plan or table type |
| perf row 10: frame each rule’s root id, text and catalog digest (the +600 M instructions of per-request hashing gone); a one-call process makes no key (lint's `off()`) | `KeyWriter` (`#[inline]`); `off()` is lint's | `KeyWriter::field(KeyField)`, `key()` |
| perf row 14: read once, look-ups before any program is prepared; an unchanged keep writes nothing; a full scope hit replays the cross-file rules | `CacheFileAdapter::read`/`keep` (complete-byte comparison); `KeptScope.whole` | `CachePort::read`, `keep(&Kept)`, `Kept::find -> ScopeLookup`, `KeptScope.whole` |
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
| store size | Django 304,275,484 B / 21,172 B; pandas 389,562,656 / 257; fastapi 58,810,561 / 328; dagster 576,177,274 / 119,097; hono 85,407 / 0; vite 298,822 / 0; ripgrep 35,989 / 0; clap 50,900 / 0 | same-window median(b139) + NF bytes |
| instructions in `ryo_cache` (G1) | fastapi, dagster, hono, ripgrep, root | +0.2% or less (below 1% of the total it is judged inside the total) |
| program total instructions (G1) | fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| allocator calls (G3) | fastapi, dagster, hono, ripgrep, root | +0.5% or less |
| warm and one-edit outputs | the cold run | equal on every run |

The retained-store targets use rows.tip in build/tm-int/runs/op-vecsdk-warm.json. Compare each CPU and wall cell
against its own matched median and floor; PG53 reports rounded CPU. Gate-outcome sections 8.4–8.6 define the gate.

| K workload | Warm CPU ms | Warm wall ms | Edit CPU ms | Edit wall ms | Store bytes |
|---|---|---|---|---|---|
| django | 87.4 | 87.8 | 474.8 | 475.3 | 2,608,985 |
| pandas | 51.1 | 51.4 | 389.2 | 389.5 | 2,731,046 |
| fastapi | 22.7 | 23.0 | 301.0 | 301.5 | 840,006 |

| Expected improvement | Expected |
|---|---|
| store Django / pandas / fastapi | 305 MB to 2.6 MB / 390 MB to 2.7 MB / 59 MB to 0.84 MB |
| one edit Django / pandas / fastapi | the three separate CPU and wall targets above |
| warm fastapi / pandas | separate CPU and wall outcomes against their fresh floors |
| warm Django | both CPU and wall within their own build 139 floors |
| dagster warm / one edit / store | below build 139 / about 1.8 s / a few MB; no calibrated K comparison |
| hono, vite, ripgrep, clap one edit | below build 139; collect a matched window |
| hono, vite, ripgrep, clap warm rerun | at build 139 within the floor (7.0 / 14.0 / 4.9 / 5.6 ms); historical K observations lack matched floors (section 11) |

There is no per-step point, so no landing-gate line. The Tastemaker kept store (2,482,937 B) is gate-outcome.md's
cell; no line here waives it (owner D4).

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::file` | `CacheLocation` (the directory and the `running_build()` identity), `I: Instruments` | edges/sdk `ryo::linter::cache::at(path)`, as `cached(file(..))`: where build 139 passes `Cache::At(dir)` (Tastemaker's check, metered warm/edit use at_with(path, kit.clone())) |
| `factory::memory` | `I: Instruments` | edges/sdk `ryo::linter::cache::memory()`, as `cached(memory(..))`: for reusable in-process linters (the SDK's Linter and Tastemaker's dry run); metered replay uses memory_with(kit.clone()); tests |
| `factory::discard` | `I: Instruments` | tests only (the null `CachePort`); a one-call process composes lint's `off()` |
| `factory::running_build` | nothing | edges/sdk `cache::at`, once per `at`; `cache::at` retains its Result for read |

`I` is generic, never `dyn`. inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`: it
holds the store as `C: CachePort + 'static` and asks it on each successfully linked runnable batch, never a branch on
which store it holds;
lint
holds that adapter as `Arc<dyn KeptRunPort>`. Empty batches skip both calls. Only runnable slots reach owner dispatch.
Link the readers before lookup opens one call-local
snapshot; query its scope per request, then consume it with port.keep. Off makes no key and does zero store I/O.
Open refusal reads once, performs zero lookups and never keeps. An all-refused round publishes nothing. For both
publication failures lint emits
`publish completed session: {e}` before returning the computed answers.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| the build identity | `BuildIdentity` in `CacheLocation`; the file adapter never reads the executable (only `running_build`, when the edge calls it) |
| a clock, allocator counter or tracing span; a measuring adapter | `I: Instruments` through the factory |
| a store, scheduler or another crate's service; a walk of the tree | none needed |
| a global or static | the memory adapter's state lives in its own `Arc<Mutex<Kept>>` |

| No flags: build 139, main or K switch | Replaced by |
|---|---|
| F4 (main): `CachePort::keeps` / `StoreKeeping` (lint asked and branched) | removed; lint is handed a kept-run adapter (`kept_run::factory::off()` or `cached(C)` over this crate's port) and asks it on each successfully linked runnable batch |
| F5 (build 139): the SDK's `Cache { None, At(PathBuf) }` enum | the SDK's `cache::off()`, `cache::memory()` and `cache::at(path)`, the last two composing `memory` and `file` |
| K: `Cache::Session` under `bench-hooks` | dropped (decision 1): one store |
| F1 (K): the `bench-hooks` counter `files_evaluated` | is measured by the SDK's injected evaluation counter |

Cache declares no Cargo features. Its private tests check direct and boxed reads and keeps, update order,
eviction, discard behavior and file failures. They inject their own Instruments mock.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `cache.read` (`Read`) | `CachePort::read`; snapshot size or read refusal once | yes |
| `cache.read.io` (`ReadIo`) | the file read | no |
| `cache.read.decode` (`ReadDecode`) | decoding the on-disk form | yes |
| `cache.keep` (`Keep`) | `CachePort::keep`; outcomes written / unchanged / unwritable | yes |
| `cache.keep.encode` (`KeepEncode`) | encoding the on-disk form | yes |
| `cache.keep.io` (`KeepIo`) | the temp file, fsync and rename | no |

Places with deliberately no point (per element): `Kept::find`, `Kept::put`, `KeyWriter::field` and `key`,
`RecordWriter` and `RecordReader` methods `tag`, `number` and `bytes`. The record format (`Records`) stays private:
every call
on it is per row or element.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | build 139's whole-session store (290 MB on Django) | dropped: one store, 2,949 lines gone | Accepted | one store; findings only |
| 2 | who makes the build identity | `factory::running_build()`, build 139's read: the binary's build id (blake3 of the binary only if a host strips the id); the edge calls it once and hands it to `file` (ledger L57) | Accepted | one build never replays another's findings |
| 3 | on an unchanged rerun, replay the cross-file rules too | lint replays only a full valid scope; cache preserves the supplied scope record | Accepted | the small store reran them every time (87 ms against 32 ms on Django) |
| 4 | what a record is | plain bytes the cache frames; lint decides what they say; the local schema test verifies the full container layout and exact opaque payload bytes | Accepted | the cache knows only bytes under keys |
| 5 | keep a file's cross-file contribution | no; one edit on Django no worse than build 139's nf139 2,313.2 ms beyond its noise floor (K measured 475 ms; the stage-3 bar is 177 ms) | Made | keeping them breaks the 2.48 MB size bar; mechanisms.md M26 |
| 6 | the warm and one-edit runs on the small store plus decision 3 | Django warm rerun and one edit no worse than build 139's nf139 85.8 ms and 2,313.2 ms (one worker, window-warm.py) beyond their noise floor, build 139 re-measured in the same window | Measured | a gate check, not a choice |
| 7 | the dropped store's tests | they go with it, eleven, the old store's stamp test among them (the small store hashes every file and keeps no stamp) | Accepted | they test a store that is not built |
| 8 | where the cache's calls are declared, and who calls them | the cache declares one port, `CachePort` (`read`, `keep`); inbound/lint's `kept_run::factory::cached(C)` is the only caller of `read` and `keep`; the product composes `memory` or `file` into it; `discard` is the tests' null store (section 9). One path: lint asks its kept-run port on each successfully linked runnable batch and never branches on the store | Accepted | owner (D4): "cache was one of our crates and concepts" / "we've worked hard to avoid ... many paths and just hve a single one"; the callers named are the PM's application |
| 9 | the key maker and the record writer and reader | public: checklist A2 counts the one builder and reader of a reachable type as reachable | Accepted | otherwise lint hashes and frames on its own: the frame defined twice |
| 10 | atomic publication | Under the directory lock merge changed scopes into the latest valid store, trim, and compare the complete encoded bytes. If different, create an exclusive unique temporary in the target directory, sync it, atomically replace findings.bin and sync the directory. A failure before replacement leaves the previous file intact. If directory sync fails after replacement, the complete new file is visible and its crash durability is unknown. Memory merges under the object lock. | Settled | M2.19 and M2.104 preserve disjoint updates and repair damage |
| 11 | the record frame | as K: a number is 8 bytes little-endian, a byte string its length as a number then its bytes (kept.rs:482-488, :528-542); lint reads and writes each discriminant with tag, exactly one byte | Made | a reading of the code: one frame, K's |
| 12 | where the scope limit is applied | at `keep`, as K drains before publish (kept.rs:184-186): `put` evicts nothing; under lock both adapters merge all offered changes into the latest snapshot, then trim to eight; `SCOPES` is `Kept`'s | Made | a reading of the code: a look-up after nine puts in one call still finds the first |
| 13 | the on-disk form | this crate's: checksum, magic, the build as length-prefixed text, then each scope's key, `whole` and files as length-prefixed records, least recent first (moves.tsv, schemas.rs row); not K's bytes | Made | structure: decision 4 makes records bytes, so K's inline answer fields are lint's record contents |
| 14 | `Kept`'s derives | Clone, Debug, Default, PartialEq, Eq (ledger L45, with `Default` so a fake outside the crate answers an empty store) | Made | structure: the memory adapter and lint's `cached` clone it; tests compare it |
| 15 | identity failure delivery | The SDK composes file with the identity Result. After reader linking, read propagates the original error only to runnable slots before admission. | Made | reading of the code, entry.rs:51-52,297; M2.16 |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| dagster warm, one edit and store size on K | integrator (gate window) | no calibrated K comparison |
| hono, vite, ripgrep, clap one edit on K | integrator (gate window) | collect matched floors |
| hono, vite, ripgrep, clap warm rerun (b139 7.0 / 14.0 / 4.9 / 5.6 ms) | integrator (gate window) | K has historical observations; measure matched floors |
| 5e10c3cbd's store (0.69 MB Django) and one edit (154 ms) | none | best measured, not restored: they replayed cross-file findings (decision 5) |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Nu-hex layout](../../PATTERN.md#63-directories)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
