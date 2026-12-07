# outbound/corpus: Technical Requirements

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.19 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.18 | the crate's build | open |

## 1. Purpose

`outbound/corpus` (package `idiomatic-sh-ryo-corpus`, library `ryo_corpus`) owns the files a request covers, as the disk
or the caller has them: it lists them, reads one, and says whether a path is there. These are three questions about one
set, asked of one authority, so they sit behind one port, `CorpusPort`. It is its own crate so that the engine has
exactly one place that touches source files: build 139's executor reads, stats and checks the disk itself in eight
places (the eighth is the project root check of `collect`, `project.rs:413-418`, answered by `root`), and this crate
puts every one of those reads back behind the port, with main's memory adapter (files given as text) and fake restored.
Picking which files a rule's path globs name is lint's.

## 2. Scope

| In | Out |
|---|---|
| listing the files of a request (`inventory`), walked from a root or listed by the caller | selecting files by path glob (inbound/lint, `PathGlobsPort`) |
| reading one file version (`read`), its bytes shared, with its stamp | grouping versions by content and slot (inbound/lint) |
| live path metadata for absence, grouping, shard weights and consulted dependencies; project root and late open detail | content digests and cache keys (outbound/cache) |
| a language's project lookups (`observe_entry`, `observed`), memoised per corpus value | the two `FileProject` bridges and the given-first answer (inbound/lint, privately; language may not import corpus) |
| the disk adapter (`ignore`) and the memory adapter (`memory`), their private test cases | the text globs a rule's `where` compares (`glob_any`, domain/operators) |
| the crate's measuring points | building the measuring adapter (edges) |

## 3. Definitions

| Term | Meaning |
|---|---|
| corpus value | one adapter built by `factory::ignore` or `factory::memory`; one per effective authority per call, shared by every request over it. |
| listed request | a request that names its files (`CorpusListing::Listed`); its inventory makes no disk call. |
| walked request | a request whose files are found by a parallel `ignore` walk of the root (`CorpusListing::Walked`). |
| stamp | `Stamp { origin, size, executable }`: what a file version is, never made up; a given file has `FileOrigin::Given` (no inode, no dates). |
| `FileBytes` | a file's bytes, shared behind a private `Arc<[u8]>`; `Clone` is a handle, never a copy. |
| `Unstable` | The observed byte count differs from the fstat length or the entry stamp differs at that fstat. |
| given-first answer | build 139's `Environment::entry` (`project.rs:637-646`): a path given beside the disk answers `File`, a prefix of one `Directory`, before the disk; lint's bridge for a file's walk, never this crate's. |
| stat family | the `stat`, `statx`, `newfstatat`, `fstat` syscalls counted by `strace -f -c` (perf row 51). |
| the kit | the injected measuring adapter `I: instrumentation::Instruments`; `InstrumentsOff` in the product. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against. |
| form C | The outer FileProject call is erased. Both lint bridges are generic over the concrete corpus. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| language (file-path words), measure (the kit) | ignore =0.4.33, thiserror =2.0.20 | inbound/lint, application/execute, application/project, edges/sdk, edges/cli, composition probe | one outer FileProject dispatch per lookup; generic corpus call |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// none: corpus offers no use case; its one port, CorpusPort (5.2), is what lint, the SDK and the command line hold

/// Instruments the inventory, walk, read, root, stat and observation operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CorpusPoint {
    /// `corpus.inventory`: one inventory call.
    Inventory,
    /// `corpus.inventory.walk`: the parallel walk of a walked request (a listed request enters none).
    InventoryWalk,
    /// `corpus.read`: one file version read.
    Read,
    /// `corpus.root`: one check of the root before a project is read.
    Root,
    /// `corpus.stat` counts live metadata checks for scheduling, absence and consulted dependencies.
    Stat,
    /// `corpus.observe_entry`: one project lookup.
    ObserveEntry,
    /// `corpus.observed`: the run's list of disk lookups.
    Observed,
    /// Counts the actual open result at closed collection.
    MissingContribution,
}
// impl From<CorpusPoint> for instrumentation::PointName: corpus.inventory, corpus.read, ..
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// The files a request covers, as the disk or the caller has them; the one place the engine touches source files.
/// At ryo_corpus::outbound::corpus::interface (main's place and name); implemented by the disk adapter, the memory
/// adapter and the fake. Each lint bridge holds its concrete corpus through a generic parameter.
pub trait CorpusPort: Send + Sync {
    /// Lists the files of one request: walks the root for `Walked`, takes the caller's paths for `Listed` with no
    /// disk call. Returns the inventory, or CorpusError when the walk fails. Called once per request.
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError>;
    /// Reads shared bytes without a metadata-size ceiling. Missing and Unreadable preserve the scan error.
    /// Unstable means byte count or entry stamp differs at the single fstat; later same-length rewrites can pass.
    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError>;
    /// Says whether the root can be read below: Usable, NotADirectory, or Unavailable with the host's text (build 139's
    /// project.rs:413-418). The memory adapter answers Usable. Called by lint once per request whose rules read the
    /// project, before the run; lint words the refusal and hands it to project (PM ruling R3).
    fn root(&self) -> RootState;
    /// Reopens a missing contribution at closed collection for the current host error or "cannot read the file".
    fn missing_contribution(&self, root: &RootPath, path: &ryo_language::FilePath) -> InputReadFailure;
    /// Returns regular-file metadata or non-file length. Only NotFound means absent. Other failures retain host text.
    /// Used for grouping, scheduling, absence and dependency checks. Saved stamps never bypass content verification.
    fn stat(&self, path: &ryo_language::FilePath) -> Result<PathStat, CorpusError>;
    /// For executable demand reuse an available stamp. Otherwise read metadata even after content failure,
    /// preserving native errors including NotFound. Given and overlay return the effective permission.
    /// Keep Unknown and Unsupported distinct.
    fn executable(&self, path: &ryo_language::FilePath) -> Result<ExecutablePermission, InputReadFailure>;
    /// Says whether a path is a file, a directory, something else, nothing, or unknown, for a project lookup. The disk
    /// adapter asks the disk once per path per corpus value (memoised; build 139's Environment::physical) and never
    /// answers from the files given beside it: the given-first answer (section 3) is lint's bridge for a file's walk,
    /// while lint's bridge for the project collection calls this alone, as build 139's collection calls physical
    /// (project.rs:224-226, :470-473). The memory adapter answers from its files and the given project inventory, as
    /// main's (memory/adapter.rs:134-169). Record non-text paths as Unknown under the original native key.
    fn observe_entry(&self, path: &std::path::Path) -> ryo_language::ObservedEntryState;
    /// Visits sorted native keys under the memo lock, lending paths for the receipt. Unknown and non-text decline
    /// text proofs. Disk visits physical observations; memory visits the lookups it answered Unknown.
    fn observed(&self, visit: impl FnMut(&std::path::Path, ryo_language::ObservedEntryState)) where Self: Sized;
}

// Listed retains the input Arc and owns only overlay replacements and additions. Consumers preserve every
// listed position, including duplicates, and append overlay-only names in adapter order. Bare listing owns no paths.
// Walked owns its entries. Memory enumerates its ordered files including duplicates and scans for the first
// matching read, stat or executable permission. Lint normalizes its own overlay before calling the factory.

```

Missing and Unreadable display as “cannot read `{path}`: {reason}”. Unstable displays “`{path}` changed while it was
read”.
TooLarge displays “`{path}` is {size} bytes, more than the four-byte offsets of the engine can name”. CorpusError
implements Display and Error. An unread slot with a supplied refusal keeps that refusal. Only a missing contribution
triggers a collection-time reopen; a successful open gives
“cannot read the file”. Both adapters open the originating slot root joined with its path. An OS failure supplies its
exact text.

### 5.3 Factories (how an edge builds it)

```rust
// ryo_corpus::outbound::corpus::factory; once per effective authority per call; only an edge calls them

/// Builds the disk corpus (the private CorpusIgnoreAdapter) over one root. Takes the root, files given beside the disk,
/// the directories the walk skips and the measuring kit (InstrumentsOff in default builds); returns the port.
pub fn ignore<I: Instruments>(root: RootPath, beside: Vec<CorpusFile>, skipped: SkippedDirectories, instruments: I)
    -> impl CorpusPort;

/// Builds the given corpus (the private CorpusMemoryAdapter) over files handed in as text. Takes the files, the host's
/// project inventory and the kit; returns the port. Construction makes no disk call.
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

/// Exclusions supplied by the edge. The adapter adds no implicit cache-directory exclusion.
#[derive(Clone, Debug)]
pub struct SkippedDirectories(pub Vec<FilePath>);

```

### 5.4 Key types

```rust
/// What a request covers: the caller's paths, or every file a walk of the root finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CorpusListing {
    /// The caller named these paths; listing them makes no disk call.
    Listed(std::sync::Arc<[FilePath]>),
    /// Walk the root.
    Walked,
}

/// One file of an inventory: a listed path nothing has looked at, or one with a stamp.
pub enum CorpusEntry<'a> {
    /// Borrows the original listed pathname for a read without allocating.
    Listed(&'a FilePath),
    /// Borrows a walked, supplied or statted entry with its observed stamp.
    Stamped(&'a StampedEntry),
}

/// Owns an entry obtained from discovery or the overlay. Its as_entry method lends the matching view.
pub enum OwnedCorpusEntry {
    /// A path from a listed request; it has no stamp until it is read.
    Listed(FilePath),
    /// A path the walk or a stat found, with its stamp.
    Stamped(StampedEntry),
}

impl OwnedCorpusEntry {
    /// Lends its path or stamped record without cloning an owned pathname.
    pub fn as_entry(&self) -> CorpusEntry<'_>;
}

/// A path with the stamp found for it.
pub struct StampedEntry {
    /// The path relative to the root.
    pub path: FilePath,
    /// What the file was when it was found.
    pub stamp: Stamp,
}

/// The files of one request.
pub enum CorpusInventory {
    /// Retains the caller sequence so repeated paths occupy their original positions.
    Listed {
        /// Shared input slice for zero pathname allocations on a bare listing.
        paths: std::sync::Arc<[FilePath]>,
        /// Replacements and additions, in their established order.
        overlay: Vec<CorpusInput>,
    },
    /// Owns discovery results including typed failures.
    Walked(Vec<CorpusInput>),
}

/// One inventory entry: readable, or refused with the host's reason.
pub enum CorpusInput {
    /// The entry can be read.
    Available(OwnedCorpusEntry),
    /// The entry's read failed; the reason is the host's text.
    ReadFailed {
        /// The entry that failed.
        entry: OwnedCorpusEntry,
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
#[derive(Clone)]
pub struct FileBytes { /* private */ }

/// What a file version is; never made up. Copy and Eq, so the read's stability check compares two stamps.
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
        /// Full native mode from the same metadata, used by the findings store.
        mode: DiskMode,
    },
    /// Given as text: no inode, no dates.
    Given,
}

/// The disk identity used with the project environment to share versions.
pub struct FileIdentity {
    /// The device number.
    pub device: DeviceNumber,
    /// The inode number.
    pub inode: InodeNumber,
}

/// Native permission bits for cache and version comparisons.
pub enum DiskMode {
    /// All POSIX mode bits from the disk metadata.
    Posix(PermissionBits),
    /// The host supplies no POSIX mode.
    Unsupported,
}

/// Exact native mode convertible to and from u32.
pub struct PermissionBits { /* private */ }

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
    /// A regular file is there, with its stamp.
    Found(StampedEntry),
    /// Nothing is there (the host said NotFound): the one answer an absence check counts as absent.
    Missing,
    /// Something is there that is not a regular file (a directory, a FIFO, a device): present, but no file to read.
    NotAFile(FileSize),
}

/// The answer of root: whether a project may be read below the corpus value's root.
pub enum RootState {
    /// The root is a directory (the disk), or there is no disk to check (files given as text).
    Usable,
    /// Something is there that is not a directory; lint prints "project root is not a directory: {root}".
    NotADirectory,
    /// The host could not say what the root is; lint prints "unavailable project root {root}: {text}".
    Unavailable(InputReadFailure),
}

/// Why a read or stat failed.
#[derive(Debug, PartialEq)]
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
    /// The byte count or the existing entry stamp disagrees with the single fstat.
    Unstable {
        /// The path asked for.
        path: FilePath,
    },
    /// An offset consumer cannot represent the size. Corpus reads impose no metadata-size limit.
    TooLarge {
        /// The path asked for.
        path: FilePath,
        /// Its size.
        size: FileSize,
    },
}
// FileSize, Nanoseconds, DeviceNumber and InodeNumber convert to and from u64; each has private storage.
```

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-CORPUS-1 | Every read, stat and existence check of a source file in the engine MUST go through `CorpusPort`; nothing else in the engine opens one. For a disk request a language's project reader may read below the root itself and names each file in `Resolved.consulted`; a given request gives it only what was handed in. | Tastemaker `io-at-boundary`; a `git grep` over application and inbound for `std::fs` reads, metadata and opens prints nothing |
| REQ-CORPUS-2 | Listed inventory MUST make no syscall. Physical lookups MUST use a native-key hash map per corpus value; hits borrow, and receipts sort borrowed keys. Only Missing counts as absent. | listed and memo counter tests; upgrades.md §5, Python CPU at one worker better beyond NF; record fastapi physical Ir remaining from 693.3 M |
| REQ-CORPUS-3 | Bytes MUST be shared, not copied: a read hands out `FileBytes`; one corpus value serves every request with equal effective authority in a call. | tests `a_given_file_is_handed_out_shared`, `file_bytes_clone_is_a_handle`, `a_path_has_one_identity_under_two_corpus_values` |
| REQ-CORPUS-4 | The adapter MUST read without a metadata-size ceiling. Refuse Unstable for a byte-count mismatch or an entry stamp differing at the one fstat. A same-length rewrite afterwards is outside the guarantee. Consumers check offset representability. | `a_read_checks_one_fstat_against_the_bytes_and_the_entrys_stamp`; adapter refuses cases |
| REQ-CORPUS-5 | No stamp MUST be made up: a listed file has none until it is read; a file given as text has no inode and no dates. | test `no_stamp_is_made_up` |

## 7. Behaviour

```gherkin
Feature: list the files of a request

  Scenario: a listed request
    Given a disk corpus value over a root
    When inventory is called with CorpusListing::Listed of three paths
    Then the inventory retains the same Arc containing all three paths in order
    And no syscall is made

  Scenario: a walked request
    Given a disk corpus value over a root with skipped directories
    When inventory is called with CorpusListing::Walked
    Then Walked owns each available file as OwnedCorpusEntry::Stamped with the walk's stamp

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
    Given a read returning one more byte than its fstat length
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

  Scenario: a path given beside the disk is looked up on the disk
    Given a disk corpus value with a file given beside the disk at given/b.py and nothing on the disk there
    When observe_entry is called for given/b.py
    Then the answer is Missing
    And observed lists given/b.py as Missing

Feature: stat and the root

  Scenario: a directory where a file was listed
    Given a disk corpus value whose root holds a directory named a.py
    When stat is called for a.py
    Then the answer is PathStat::NotAFile(size), which no absence check counts as absent

  Scenario: a root that is not there
    Given a disk corpus value over a root that does not exist
    When root is called
    Then the answer is RootState::Unavailable with the host's text
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 50: file versions shared by inode; bytes shared, not copied (Ryo workspace: 38,645 shared versions; 23,076,649 duplicate source bytes avoided) | one corpus value per effective authority per call; `FileBytes` (`Arc<[u8]>`); `Stamp.origin`'s `FileIdentity` | `FileVersion.bytes: FileBytes`, `FileOrigin::Disk { identity }`; lint groups by bytes, permission mask and environment |
| row 51: a listed inventory makes no syscall; absence from the read (stat-family calls on the Tastemaker check 119,444 -> 57,985; +2.0% CPU removed) | `CorpusIgnoreAdapter::inventory` (Listed), `read` (`Missing`), one `fstat` | `inventory(CorpusListing)`, `CorpusError::Missing` |
| row 4: a project environment only for files whose language uses the project | `observe_entry` memoised per path, asked only by a `FileProject` lookup | `observe_entry(&std::path::Path) -> ObservedEntryState` |
| row 10: repeated request hashing cost 600 M instructions | file hashing on every read would add unmeasured work; the keeping adapter digests each listed version | no key in FileVersion |

| Mechanism it must not change | Why |
|---|---|
| M30: a read computes no content hash (RELOCATE) | row 10 |
| M31: one `fstat` per read; a listed file's absence known from that read (RELOCATE) | row 51 |
| M32: one path-glob implementation (lint's) | none here |
| M35: the project's disk memo, one per corpus value, the `FileProject` bridges lint's (RELOCATE) | row 4 |
| one read per file version, inside the worker | row 50 |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| stat-family syscalls on fastapi, hono, ripgrep at one worker and captured check replay at one and ten workers | build 139 in the same run | at or below |
| G1 instructions in `ryo_corpus` and the program total | measured beside the new tree on fastapi, dagster, hono, ripgrep, root | +0.2% or less (a crate under 1% judged inside the total) |
| G3 allocator calls | the same five | +0.5% or less |
| CPU one worker and peak one worker of the Ruff, Oxlint, Clippy benches | nf139 medians | `median(new) <= median(b139) x (1 + NF)` |
| Tastemaker one-worker CPU | its floor | within the floor once measured |
| landing-gate lines `corpus.read`, `corpus.observe_entry`, `corpus.stat` | build 139 with InstrumentsOff | +0.2% instructions or less on fastapi and dagster |
| Upgrade 5, Python CPU at one worker | improve beyond NF; identical membership rows | record fastapi physical Ir remainder against control zero |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `factory::ignore` | `RootPath`, `Vec<CorpusFile>`, `SkippedDirectories`, `I: Instruments` | edges/sdk, edges/cli (via lint's concrete disk factory), the probe |
| `factory::memory` | `Vec<CorpusFile>`, `GivenProjectInventory`, `I: Instruments` | edges/sdk, edges/cli (lint's `given_corpus`), tests |
| `CorpusFake` (private unit tests) | test-controlled inventory and read results | tests in this crate |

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

`CorpusListing::{Listed, Walked}` is data (the request's files), not a switch. Corpus has no Cargo features.
Its private unit tests exercise the adapters with local data and mocks.

Lint calls the injected concrete CorpusPort::inventory once per request. The disk adapter starts the parallel walk
for Walked and consumes caller paths for Listed. Its entry predicate and metadata extraction are private per-entry work.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `corpus.inventory` (`Inventory`) | around `inventory`, outcomes `ok`, `error` | out: entries listed |
| `corpus.inventory.walk` (`InventoryWalk`) | around the parallel walk (a listed inventory enters none) | out: entries walked |
| `corpus.read` (`Read`) | around `read`; outcomes `read`, `missing`, `unreadable`, `unstable` | no |
| `corpus.root` (`Root`) | around `root`; outcomes `usable`, `not_a_directory`, `unavailable` | no |
| `corpus.stat` (`Stat`) | around `stat`; outcomes `found`, `missing`, `not_a_file`, `error` | no |
| `corpus.observe_entry` (`ObserveEntry`) | around `observe_entry`; outcomes `file`, `directory`, `other`, `missing`, `unknown` | no |
| `corpus.missing_contribution` (`MissingContribution`) | around the slot open, outcomes `open_error`, `opened` | no |
| `corpus.observed` (`Observed`) | around `observed` | out: observations |

Use the typed OutcomeName constants in corpus/constants.rs at every emission.

Places with deliberately no point: one walked entry's metadata (per element); a listed path observed (per element); the
read's stability check, `agree` (per element); `FileBytes::bytes` (per element).

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Where do the file words live, and may outbound import outbound? | corpus imports language; one outbound crate may import another when there is no loop, written into the plan | Accepted | main imports it the same way; no change to two sheets |
| 2 | One path-glob implementation? | Yes: the SDK's fast one, with `select` added and the scan-equality tests first; it now lives in lint | Accepted | two implementations of one concept, the fast one private to the SDK |
| 3 | Should every read compute a content hash? | No: the corpus gives identity and bytes; the cache hashes only what it keeps | Accepted | row 10 measured repeated request hashing (+600 M instructions); hashing every file read would add unmeasured work |
| 4 | Restore the memory adapter, the corpus fake and the globs fake? | Restore the adapter and private unit-test fakes (D8); lint owns the globs fake | Accepted | Owner D8: "crates should be self contained" / "you can just mock the fixutr". Corpus tests use local mocks and directly check its implementations. The crate exports no test code. |
| 5 | Check a read's stability with one `fstat` or two? | One | Accepted | compare the observed byte count and existing entry stamp; same-length later writes can pass |
| 6 | Which requests share a corpus? | Share a given corpus only for equal roots, ordered effective files (bytes and permission), entry evidence and completeness. Pass the listing per request. | Accepted | Preserve distinct observation answers and proofs within the batch. |
| 7 | One shared port or a separate trait per operation? | One port, `CorpusPort`, with its calls and private adapter tests; lint holds it directly | Accepted | the calls share one memo and one value per effective authority per call; one trait per call would add a sharing scheme no caller asks for |
| 8 | Which platforms does the disk adapter build for? | Unix only: the adapter's `cfg(unix)`/`cfg(not(unix))` pairs (`adapter.rs:215-230`, `:356-371`) keep their unix arms, and `FileIdentity` reads `MetadataExt` with no platform arm | Made | a reading of the code: build 139's executor uses `std::os::unix::fs::MetadataExt` with no cfg (`check_session.rs:735`), so build 139 builds on unix only; no answer changes |
| 9 | Does the disk adapter's `observe_entry` answer the files given beside the disk first? | No: it asks the disk alone, memoised (`Environment::physical`); lint's bridge for a file's walk answers a given path `File` and a prefix of one `Directory` first (`Environment::entry`), and lint's bridge for the project collection calls `observe_entry` alone | Made | a reading of the code: build 139's collection and `read_file` call `physical` (`project.rs:224-226`, `:470-473`), only `FileProject::entry` checks `supplied` (`:637-646`); only walk lookups satisfied by the supplied overlay bypass the physical memo (`:613-614`) |
| 10 | How does lint check the project root before the run (PM ruling R3)? | The port call, `root() -> RootState { Usable, NotADirectory, Unavailable(InputReadFailure) }`; the memory adapter answers `Usable`; lint words build 139's two refusals with the host's text | Made | structure: build 139 reads `std::fs::metadata(root)` in `collect` (`project.rs:413-418`); the root probe distinguishes non-directory from unavailable with host text, and a listed inventory makes no syscall |
| 11 | How does `stat` tell a path that is not a regular file from one that is not there? | Three answers: `Found`, `NotAFile(size)`, `Missing` (NotFound alone); other host errors are `Unreadable` | Made | structure (ledger L50): build 139's absence checks count NotFound alone (`closed_workers.rs:33-34`, `check_session.rs:209-210`) while its stat folds a non-file into "not found" (`adapter.rs:150`); worker.rs:117-122 uses metadata length for both regular and non-regular entries |
| 12 | What does the memory adapter list for `Listed`, and what does its `observed` hold? | `Walked` lists every supplied file in order, including duplicates; `Listed(paths)` retains the Arc and lends its paths; `observed` lists every lookup it answered `Unknown` | Made | a reading of the code: main's memory inventory lists every given file (`memory/adapter.rs:88-101`) and lint's `Corpus::Given` names no listing; build 139 keeps no proof for a given environment's lookups (`stored.rs:1443`, test `:1590-1594`) |
| 13 | Which physical memo does corpus build? | Upgrade 5: native-key hash map with sorted borrowed receipt enumeration from the start. | Accepted | Owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat"; fastapi physical lookup 693.3 M Ir, upgrades.md §5.4. |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| the syscall arithmetic of the draft against build 139 | the build (the strace gate) | argued by construction, not measured |
| how many project lookups dagster or the Tastemaker check makes | the build | the allocation removed from `observe_entry` is argued per lookup, not counted |
| lint's content grouping keyed on `FileVersion.bytes` plus permission and environment, as `check_session.rs:799` does | inbound/lint | argued from the code, not tried |
| A dotted-path memo across files in a language | gate | No run-lived language state is agreed. Record residual physical lookup instructions (upgrades.md §5.6). |
| `tm check` and a compile of the draft lines | the build | not run at drafting |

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
