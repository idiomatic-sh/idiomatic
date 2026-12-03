# outbound/corpus: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.19 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.18 | the crate's build | open |

## 1. Purpose

`outbound/corpus` (package `idiomatic-sh-ryo-corpus`, library `ryo_corpus`) owns the files a request covers, as the disk
   or
the caller has them: it lists them, reads one, and says whether a path is there. These are three questions about one
   set,
asked of one authority, so they sit behind one port, `CorpusPort`. It is its own crate so that the engine has exactly
   one
place that touches source files: build 139's executor reads, stats and checks the disk itself in seven places, and this
crate puts every one of those reads back behind the port, with main's memory adapter (files given as text) and fake
restored. Picking which files a rule's path globs name is lint's.

## 2. Scope

| In | Out |
|---|---|
| listing the files of a request (`inventory`), walked from a root or listed by the caller | selecting files by path glob (inbound/lint, `PathGlobsPort`) |
| reading one file version (`read`), its bytes shared, with its stamp | grouping versions by content and slot (application/execute) |
| stat of one path (`stat`) for the kept store's warm check | hashing what is kept, stamp-trust rules (outbound/cache) |
| a language's project lookups (`observe_entry`, `observed`), memoised per corpus value | the `FileProject` bridge (inbound/lint, privately; language may not import corpus) |
| the disk adapter (`ignore`) and the memory adapter (`memory`), the fake and the contract | the text globs a rule's `where` compares (`glob_any`, domain/operators) |
| the crate's measuring points | building the measuring adapter (edges) |

## 3. Definitions

| Term | Meaning |
|---|---|
| corpus value | one adapter built by `factory::ignore` or `factory::memory`; one per root (or given files) per call, shared by every request over it. |
| listed request | a request that names its files (`CorpusListing::Listed`); its inventory makes no disk call. |
| walked request | a request whose files are found by a parallel `ignore` walk of the root (`CorpusListing::Walked`). |
| stamp | `Stamp { origin, size, executable }`: what a file version is, never made up; a given file has `FileOrigin::Given` (no inode, no dates). |
| `FileBytes` | a file's bytes, shared behind a private `Arc<[u8]>`; `Clone` is a handle, never a copy. |
| `Unstable` | the refusal of a file rewritten while it was read, found with one `fstat`. |
| stat family | the `stat`, `statx`, `newfstatat`, `fstat` syscalls counted by `strace -f -c` (perf row 51). |
| the kit | the injected measuring adapter `I: ryo_measure::instruments::interface::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| form C | PATTERN.md section 7: a collaborator crossed once per root or file is held as `Box<dyn ..Port>`. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| language (file-path words), measure (the kit) | ignore =0.4.33, thiserror =2.0.20 | inbound/lint (`disk_corpus`, `given_corpus`), edges/sdk, edges/cli, the composition probe | file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// none: corpus offers no use case; its one port, CorpusPort (5.2), is what lint, the SDK and the command line hold

/// The crate's measuring points, each with its stable name; entered around the five port calls and the walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorpusPoint {
    /// `corpus.inventory`: one inventory call.
    Inventory,
    /// `corpus.inventory.walk`: the parallel walk of a walked request (a listed request enters none).
    InventoryWalk,
    /// `corpus.read`: one file version read.
    Read,
    /// `corpus.stat`: one path checked on a warm run.
    Stat,
    /// `corpus.observe_entry`: one project lookup.
    ObserveEntry,
    /// `corpus.observed`: the run's list of disk lookups.
    Observed,
}
// impl From<CorpusPoint> for ryo_measure::instruments::types::PointName: corpus.inventory, corpus.read, ..
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The files a request covers, as the disk or the caller has them; the one place the engine touches source files.
/// At ryo_corpus::outbound::corpus::interface (main's place and name); implemented by the disk adapter, the memory
/// adapter and the fake; held by lint, the SDK and the command line as Box<dyn CorpusPort> (form C).
pub trait CorpusPort: Send + Sync {
    /// Lists the files of one request: walks the root for `Walked`, takes the caller's paths for `Listed` with no
    /// disk call. Returns the inventory, or CorpusError when the walk fails. Called once per request.
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;
    /// Reads one file version with one fstat: the bytes, shared, and their stamp. Fails with Missing (absent, with the
    /// host's text), Unreadable, Unstable (rewritten mid-read) or TooLarge. Called once per file version, in its worker.
    fn read(&self, entry: &CorpusEntry) -> Result<FileVersion, CorpusError>;
    /// Stats one path: Found with its stamp, or Missing. Called per path the kept store checks on a warm run, or when
    /// one path is seen under two roots.
    fn stat(&self, path: &ryo_language::FilePath) -> Result<PathStat, CorpusError>;
    /// Says whether a path is a file, a directory or nothing, for a language's project lookup; asks the disk once per
    /// path per corpus value (memoised). Called per project lookup.
    fn observe_entry(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::ObservedEntryState;
    /// Appends every path observe_entry asked the disk about, for the kept store. Called once per run.
    fn observed(&self, into: &mut Vec<ryo_language::EntryObservation>);
}

/// Behind `fixtures`, beside the port: runs the cases every implementation must pass. Takes the implementation; panics
/// on the first case it fails.
pub fn check(adapter: &impl CorpusPort);
```

### 5.3 Factories (how an edge builds it)

```rust
// ryo_corpus::outbound::corpus::factory; once per root (or given files) per call; only an edge calls them

/// Builds the disk corpus (the private CorpusIgnoreAdapter) over one root. Takes the root, files given beside the disk,
/// the directories the walk skips and the measuring kit (InstrumentsOff in default builds); returns the port.
pub fn ignore<I: Instruments>(root: RootPath, beside: Vec<CorpusFile>, skipped: SkippedDirectories, instruments: I)
    -> impl CorpusPort;

/// Builds the given corpus (the private CorpusMemoryAdapter) over files handed in as text. Takes the files, the host's
/// project inventory and the kit; returns the port. It makes no disk call.
pub fn memory<I: Instruments>(files: Vec<CorpusFile>, inventory: GivenProjectInventory, instruments: I)
    -> impl CorpusPort;

/// One file handed to a factory: given beside the disk, or as text.
pub struct CorpusFile {
    /// Whether the file is executable, as the caller says.
    pub executable: ExecutablePermission,
    /// Its path relative to the root.
    pub path: FilePath,
    /// Its bytes, shared.
    pub bytes: FileBytes,
}

/// The directory names the walk never enters (the store's own directory among them).
pub struct SkippedDirectories(pub Vec<Box<str>>);

/// Behind `fixtures`: a fake corpus with private fields, for tests in this crate and others; implements CorpusPort.
pub struct CorpusFake;
```

### 5.4 Key types

```rust
/// What a request covers: the caller's paths, or every file a walk of the root finds.
pub enum CorpusListing {
    /// The caller named these paths; listing them makes no disk call.
    Listed(Vec<FilePath>),
    /// Walk the root.
    Walked,
}

/// One file of an inventory: a listed path nothing has looked at, or one with a stamp.
pub enum CorpusEntry {
    /// A path from a listed request; it has no stamp until it is read.
    Listed(FilePath),
    /// A path the walk or a stat found, with its stamp.
    Stamped(StampedEntry),
}

/// A path with the stamp found for it.
pub struct StampedEntry {
    /// The path relative to the root.
    pub path: FilePath,
    /// What the file was when it was found.
    pub stamp: Stamp,
}

/// The files of one request.
pub struct CorpusInventory(pub Vec<CorpusInput>);

/// One inventory entry: readable, or refused with the host's reason.
pub enum CorpusInput {
    /// The entry can be read.
    Available(CorpusEntry),
    /// The entry's read failed; the reason is the host's text.
    ReadFailed {
        /// The entry that failed.
        entry: CorpusEntry,
        /// Why, in the host's words.
        reason: InputReadFailure,
    },
    /// The path cannot be read at all.
    Unreadable {
        /// The path refused.
        path: FilePath,
        /// Why, in the host's words.
        reason: InputReadFailure,
    },
}

/// One file version: its bytes and its stamp.
pub struct FileVersion {
    /// The bytes, shared, never copied.
    pub bytes: FileBytes,
    /// What the file was when read.
    pub stamp: Stamp,
}

/// A file's bytes, shared behind a private Arc<[u8]>; bytes() lends them, From<Bytes> builds one, Clone shares.
pub struct FileBytes { /* private */ }

/// What a file version is; never made up.
pub struct Stamp {
    /// Where it came from: the disk, with identity and times, or given as text.
    pub origin: FileOrigin,
    /// Its size in bytes.
    pub size: FileSize,
    /// Whether it is executable.
    pub executable: ExecutablePermission,
}

/// Where a file version came from.
pub enum FileOrigin {
    /// Read from the disk.
    Disk {
        /// Device and inode: one identity per path, under every corpus value.
        identity: FileIdentity,
        /// Last write time.
        modified: Nanoseconds,
        /// Last status change time.
        changed: Nanoseconds,
    },
    /// Given as text: no inode, no dates.
    Given,
}

/// A file's identity on the disk, used to share one version between roots.
pub struct FileIdentity {
    /// The device number.
    pub device: DeviceNumber,
    /// The inode number.
    pub inode: InodeNumber,
}

/// Whether a file is executable (the `filesystem.executable` column).
pub enum ExecutablePermission {
    /// A POSIX file with an execute bit.
    PosixExecutable,
    /// A POSIX file without one.
    PosixNotExecutable,
    /// The host did not say.
    Unknown,
    /// The host has no such bit.
    Unsupported,
}

/// The answer of stat.
pub enum PathStat {
    /// A file is there, with its stamp.
    Found(StampedEntry),
    /// Nothing is there.
    Missing,
}

/// Why a read or stat failed.
pub enum CorpusError {
    /// The file is absent; known from the read itself, with the host's text.
    Missing {
        /// The path asked for.
        path: FilePath,
        /// The host's text.
        reason: InputReadFailure,
    },
    /// The file is there but cannot be read.
    Unreadable {
        /// The path asked for.
        path: FilePath,
        /// The host's text.
        reason: InputReadFailure,
    },
    /// The file was rewritten while it was read (one fstat checked against the bytes and the stamp).
    Unstable {
        /// The path asked for.
        path: FilePath,
    },
    /// The file is over the size limit.
    TooLarge {
        /// The path asked for.
        path: FilePath,
        /// Its size.
        size: FileSize,
    },
}
// FileSize, Nanoseconds, DeviceNumber, InodeNumber: pub u64 newtypes; InputReadFailure(pub Box<str>)
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CORPUS-1 | Every read, stat and existence check of a source file in the engine MUST go through `CorpusPort`; nothing else in the engine opens one. For a disk request a language's project reader may read below the root itself and names each file in `Resolved.consulted`; a given request gives it only what was handed in. | Tastemaker `io-at-boundary`; a `git grep` over application and inbound for `std::fs` reads, metadata and opens prints nothing |
| REQ-CORPUS-2 | The crate MUST make no disk call it does not need: a listed request is listed with no disk call; a file's absence, executable bit and refusal text all come from its one read. | tests `a_listed_inventory_makes_no_syscall`, `the_disk_is_asked_once_per_path_and_observed_lists_exactly_those`; the strace gate |
| REQ-CORPUS-3 | Bytes MUST be shared, not copied: a read hands out `FileBytes`; one corpus value serves every request over the same root in a call. | tests `a_given_file_is_handed_out_shared`, `file_bytes_clone_is_a_handle`, `a_path_has_one_identity_under_two_corpus_values` |
| REQ-CORPUS-4 | A file rewritten mid-read MUST be refused as `Unstable`, with one `fstat`, not two. | tests `a_file_that_changes_while_it_is_read_is_refused_as_unstable`, `a_read_checks_one_fstat_against_the_bytes_and_the_entrys_stamp` |
| REQ-CORPUS-5 | No stamp MUST be made up: a listed file has none until it is read; a file given as text has no inode and no dates. | test `no_stamp_is_made_up` |

## 7. Behaviour

```gherkin
Feature: list the files of a request

  Scenario: a listed request
    Given a disk corpus value over a root
    When inventory is called with CorpusListing::Listed of three paths
    Then the inventory holds the three paths as CorpusEntry::Listed
    And no syscall is made

  Scenario: a walked request
    Given a disk corpus value over a root with skipped directories
    When inventory is called with CorpusListing::Walked
    Then each file found by the parallel walk is a CorpusEntry::Stamped with the walk's stamp

Feature: read one file version

  Scenario: a file read
    Given a listed entry for a file of 100 bytes
    When read is called
    Then the answer is a FileVersion whose bytes are the file's and whose stamp has FileOrigin::Disk
    And one fstat is made

  Scenario: a file that is not there
    Given a listed entry for a path where no file is
    When read is called
    Then the answer is CorpusError::Missing with the host's text

  Scenario: a file rewritten while it is read
    Given a file that grows while it is read
    When read is called
    Then the answer is CorpusError::Unstable

  Scenario: a given file
    Given a memory corpus value with one file given as text
    When read is called twice
    Then both FileVersions share one buffer
    And the stamp has FileOrigin::Given

Feature: project lookups

  Scenario: the disk is asked once per path
    Given a disk corpus value
    When observe_entry is called twice for one path
    Then the disk is asked once
    And observed lists exactly that path

  Scenario: a given path
    Given a memory corpus value with a file at a/b.py
    When observe_entry is called for a/b.py and for a
    Then the answers are File and Directory without the disk
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 50: file versions shared by inode; bytes shared, not copied (Ryo workspace: 38,645 shared versions; 23,076,649 duplicate source bytes avoided) | one corpus value per root per call; `FileBytes` (`Arc<[u8]>`); `Stamp.origin`'s `FileIdentity` | `FileVersion.bytes: FileBytes`, `FileOrigin::Disk { identity }`; the content half is execute's |
| row 51: a listed inventory makes no syscall; absence from the read (stat-family calls on the Tastemaker check 119,444 -> 57,985; +2.0% CPU removed) | `CorpusIgnoreAdapter::inventory` (Listed), `read` (`Missing`), one `fstat` | `inventory(CorpusListing)`, `CorpusError::Missing` |
| row 4: a project environment only for files whose language uses the project | `observe_entry` memoised per path, asked only by a `FileProject` lookup | `observe_entry(SourcePath<'_>) -> ObservedEntryState` |
| row 10: keys only when the cache keeps (hashing every read measured at +600 M instructions) | no content hash in a read | `Stamp`, one type; no key in `FileVersion` |

| Mechanism it must not change | Why |
|---|---|
| M30: a read computes no content hash (RELOCATE) | row 10 |
| M32: one path-glob implementation (lint's) | none here |
| one read per file version, inside the worker | row 50 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| stat-family syscalls on the fastapi, hono, ripgrep linter runs, one worker | build 139 in the same run | at or below |
| G1 instructions in `ryo_corpus` and the program total | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (a crate under 1% judged inside the total) |
| G3 allocator calls | the same five | +0.5% or less |
| CPU one worker and peak one worker of the Ruff, Oxlint, Clippy benches | nf139 medians | `median(new) <= median(b139) x (1 + NF)` |
| Tastemaker one-worker CPU | its floor | within the floor once measured |
| landing-gate lines `corpus.read`, `corpus.observe_entry`, `corpus.stat` | build 139 with InstrumentsOff | +0.2% instructions or less on fastapi and dagster |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::ignore` | `RootPath`, `Vec<CorpusFile>`, `SkippedDirectories`, `I: Instruments` | edges/sdk, edges/cli (boxed into lint's `disk_corpus`), the probe |
| `factory::memory` | `Vec<CorpusFile>`, `GivenProjectInventory`, `I: Instruments` | edges/sdk, edges/cli (lint's `given_corpus`), tests |
| `CorpusFake` (fixtures) | nothing | tests in this crate and others |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a thread pool (no rayon; the `ignore` walk runs its own threads) | not used |
| a content hash or key | the cache hashes what it keeps |
| a clock, allocator counter or measuring adapter | `I` through the factory |
| another crate's service, the `FileProject` bridge, the path-glob selection memo | not used |
| a global or static (the test disk-call counter is an instance field) | not used |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the executor's `Authority::{Disk, Given}` enum, switched per request | two adapters, `ignore` and `memory`, picked by the edge |
| `listed` (a stat per named file) | a listed inventory is the caller's paths, no syscall |
| the before-and-after `fstat` pair (main) | one `fstat` per read |
| F7: the whole-call memo conditioned on `Corpus::Given` | lint's (latent), nothing here |

`CorpusListing::{Listed, Walked}` is data (the request's files), not a switch. The only feature is the test-only
`fixtures`.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `corpus.inventory` (`Inventory`) | around `inventory` | out: entries listed |
| `corpus.inventory.walk` (`InventoryWalk`) | around the parallel walk (a listed inventory enters none) | out: entries walked |
| `corpus.read` (`Read`) | around `read`; outcomes `read`, `missing`, `unreadable`, `unstable`, `too_large` | no |
| `corpus.stat` (`Stat`) | around `stat`; outcomes `found`, `missing` | no |
| `corpus.observe_entry` (`ObserveEntry`) | around `observe_entry`; outcomes `file`, `directory`, `nothing` | no |
| `corpus.observed` (`Observed`) | around `observed` | out: observations |

Places with deliberately no point: one walked entry's metadata (per element); a listed path observed (per element); the
read's stability check, `agree` (per element); `FileBytes::bytes` (per element).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where do the file words live, and may outbound import outbound? | corpus imports language; one outbound crate may import another when there is no loop, written into the plan | Accepted | main imports it the same way; no change to two sheets |
| 2 | One path-glob implementation? | Yes: the SDK's fast one, with `select` added and the scan-equality tests first; it now lives in lint | Accepted | two implementations of one concept, the fast one private to the SDK |
| 3 | Should every read compute a content hash? | No: the corpus gives identity and bytes; the cache hashes only what it keeps | Accepted | hashing every read measured at +600 M instructions, paid by runs that keep nothing |
| 4 | Restore the memory adapter, the corpus fake and the globs fake? | Yes, all three (the globs fake is lint's) | Accepted | a designed contract is not dropped for having no caller; given requests then go through the port |
| 5 | Check a read's stability with one `fstat` or two? | One | Accepted | two adds a syscall per file and undoes part of row 51 |
| 6 | One corpus value per root per call, or per request? | One per root per call, the listing passed to `inventory` | Accepted | requests over one root share reads and disk lookups, as build 139's one `Environment` does |
| 7 | One port with five calls, or five one-call contracts? | One port, `CorpusPort`, with its five calls and its contract beside it; lint holds it directly | Accepted | the five calls share one memo and one value per root per call; five traits would add a sharing scheme no caller asks for |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the syscall arithmetic of the draft against build 139 | the build (the strace gate) | argued by construction, not measured |
| how many project lookups dagster or the Tastemaker check makes | the build | the allocation removed from `observe_entry` is argued per lookup, not counted |
| execute's content grouping keyed on `FileVersion.bytes` plus permission and environment, as `check_session.rs:799` does | application/execute | argued from the code, not tried |
| the stamp-trust rules (`older_than`: both times before the run's start) | outbound/cache | a keeping policy; not agreed between the two sheets |
| `tm check` and a compile of the draft lines | the build | not run at drafting |
