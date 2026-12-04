// Compile probes of outbound/corpus: its listed port used the way the moved adapters and their callers use it.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ryo_corpus::outbound::corpus::factory::{ignore, memory};
use ryo_corpus::outbound::corpus::fixtures::contract::check;
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use ryo_corpus::{
    CorpusEntry, CorpusError, CorpusInput, CorpusInventory, CorpusListing, DeviceNumber, ExecutablePermission,
    FileBytes, FileIdentity, FileOrigin, FileSize, FileVersion, InodeNumber, InputReadFailure, Nanoseconds, PathStat,
    RootState, SkippedDirectories, Stamp, StampedEntry,
};
use ryo_language::{
    Bytes, EntryObservation, FilePath, FileProject, GivenProjectInventory, ObservedEntryState,
    ProjectInventoryCompleteness, ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_measure::InstrumentsOff;

/// Nanoseconds since 1970 from the seconds and nanoseconds the host gives, zero for a time before it.
fn since_epoch(seconds: i64, nanos: i64) -> Nanoseconds {
    Nanoseconds(
        u64::try_from(seconds)
            .unwrap_or(0)
            .saturating_mul(1_000_000_000)
            .saturating_add(u64::try_from(nanos).unwrap_or(0)),
    )
}

/// Findings 2 and 16: the stamp of a disk file is a private function of the ignore adapter, never a public
/// `From<&std::fs::Metadata>`, and it reads the unix metadata with no platform arm (mirrors
/// `let inode = (meta.dev(), meta.ino(), src.environment.as_ref().map(|e| &e.id));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:783).
fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        origin: FileOrigin::Disk {
            identity: FileIdentity { device: DeviceNumber(meta.dev()), inode: InodeNumber(meta.ino()) },
            modified: since_epoch(meta.mtime(), meta.mtime_nsec()),
            changed: since_epoch(meta.ctime(), meta.ctime_nsec()),
        },
        size: FileSize(meta.len()),
        executable: if meta.mode() & 0o111 != 0 {
            ExecutablePermission::PosixExecutable
        } else {
            ExecutablePermission::PosixNotExecutable
        },
    }
}

/// Finding 3: the restated stability rows compare the entry's own stamp (a walked or stat'ed entry) with the read's one
/// `fstat`, and the bytes read with the size it gave (mirrors `if before == after && read.0 == before.size.0 {`
/// @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:234).
fn agree(entry: &CorpusEntry, read: &Stamp, bytes: FileSize) -> bool {
    let same = match entry {
        CorpusEntry::Stamped(found) => found.stamp == *read,
        CorpusEntry::Listed(_) => true,
    };
    same && bytes == read.size
}

/// The path an entry names, listed or stamped.
fn path_of(entry: &CorpusEntry) -> &FilePath {
    match entry {
        CorpusEntry::Listed(path) => path,
        CorpusEntry::Stamped(found) => &found.path,
    }
}

/// A file given beside the disk: its bit and its shared bytes.
struct Given {
    /// Whether the caller says it is executable.
    executable: ExecutablePermission,
    /// Its bytes, shared with every version handed out.
    bytes: FileBytes,
}

/// A disk corpus written as the ignore adapter is: the root, the files given beside it, and the one memo of disk lookups
/// every worker shares, keyed by `PathBuf` so a hit borrows (mirrors `pub observations:
/// std::sync::Mutex<(usize, BTreeMap<std::path::PathBuf, l::ObservedEntryState>)>,`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:591).
struct DiskCorpus {
    /// The repository root every path is below.
    root: RootPath,
    /// Files given beside the disk, by path: listed, read and stat'ed in place of the disk's.
    beside: BTreeMap<FilePath, Given>,
    /// Every disk lookup `observe_entry` made, for the life of the value.
    memo: Mutex<BTreeMap<PathBuf, ObservedEntryState>>,
}

impl DiskCorpus {
    /// The path below the root.
    fn below(&self, path: &str) -> PathBuf {
        Path::new(&*self.root.0).join(path)
    }

    /// The stamp of a given file: no inode, no dates.
    fn given_stamp(given: &Given, size: FileSize) -> Stamp {
        Stamp { origin: FileOrigin::Given, size, executable: given.executable }
    }
}

/// The host's text of an I/O error.
fn host_text(error: &std::io::Error) -> InputReadFailure {
    InputReadFailure(error.to_string().into())
}

/// Findings 2, 3, 5, 6, 16 and PM ruling R3: the port is implementable in safe Rust by an adapter holding a `Mutex`ed
/// map, with each call's build 139 body (lint's recording fake implements it the same way).
impl CorpusPort for DiskCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let mut entries: Vec<CorpusInput> = match listing {
            CorpusListing::Walked => Vec::new(),
            CorpusListing::Listed(paths) => paths
                .into_iter()
                .filter(|path| !self.beside.contains_key(path))
                .map(|path| CorpusInput::Available(CorpusEntry::Listed(path)))
                .collect(),
        };
        entries.extend(self.beside.iter().map(|(path, given)| {
            let size = FileSize(u64::try_from(given.bytes.bytes().0.len()).unwrap_or(u64::MAX));
            CorpusInput::Available(CorpusEntry::Stamped(StampedEntry {
                path: path.clone(),
                stamp: Self::given_stamp(given, size),
            }))
        }));
        Ok(CorpusInventory(entries))
    }

    fn read(&self, entry: &CorpusEntry) -> Result<FileVersion, CorpusError> {
        let path = path_of(entry);
        if let Some(given) = self.beside.get(path) {
            let size = FileSize(u64::try_from(given.bytes.bytes().0.len()).unwrap_or(u64::MAX));
            return Ok(FileVersion { bytes: given.bytes.clone(), stamp: Self::given_stamp(given, size) });
        }
        let refuse = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => CorpusError::Missing { path: path.clone(), reason: host_text(&error) },
            _ => CorpusError::Unreadable { path: path.clone(), reason: host_text(&error) },
        };
        let file = std::fs::File::open(self.below(&path.0)).map_err(refuse)?;
        let stamp = stamp_of(&file.metadata().map_err(refuse)?);
        if stamp.size.0 > u64::from(u32::MAX) {
            return Err(CorpusError::TooLarge { path: path.clone(), size: stamp.size });
        }
        let mut bytes = Vec::with_capacity(usize::try_from(stamp.size.0).unwrap_or(0).saturating_add(1));
        let read = (&file).take(stamp.size.0.saturating_add(1)).read_to_end(&mut bytes).map_err(refuse)?;
        if !agree(entry, &stamp, FileSize(u64::try_from(read).unwrap_or(u64::MAX))) {
            return Err(CorpusError::Unstable { path: path.clone() });
        }
        Ok(FileVersion { bytes: FileBytes::from(Bytes(bytes)), stamp })
    }

    fn root(&self) -> RootState {
        match std::fs::metadata(&*self.root.0) {
            Ok(meta) if meta.is_dir() => RootState::Usable,
            Ok(_) => RootState::NotADirectory,
            Err(error) => RootState::Unavailable(host_text(&error)),
        }
    }

    fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError> {
        if let Some(given) = self.beside.get(path) {
            let size = FileSize(u64::try_from(given.bytes.bytes().0.len()).unwrap_or(u64::MAX));
            return Ok(PathStat::Found(StampedEntry { path: path.clone(), stamp: Self::given_stamp(given, size) }));
        }
        match std::fs::metadata(self.below(&path.0)) {
            Ok(meta) if meta.is_file() => {
                Ok(PathStat::Found(StampedEntry { path: path.clone(), stamp: stamp_of(&meta) }))
            }
            Ok(_) => Ok(PathStat::NotAFile),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PathStat::Missing),
            Err(error) => Err(CorpusError::Unreadable { path: path.clone(), reason: host_text(&error) }),
        }
    }

    fn observe_entry(&self, path: SourcePath<'_>) -> ObservedEntryState {
        let mut memo = self.memo.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&state) = memo.get(Path::new(path.0)) {
            return state;
        }
        let state = match std::fs::metadata(self.below(path.0)) {
            Ok(meta) if meta.is_file() => ObservedEntryState::File,
            Ok(meta) if meta.is_dir() => ObservedEntryState::Directory,
            Ok(_) => ObservedEntryState::Other,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => ObservedEntryState::Missing,
            Err(_) => ObservedEntryState::Unknown,
        };
        let _: Option<ObservedEntryState> = memo.insert(PathBuf::from(path.0), state);
        state
    }

    fn observed(&self, into: &mut Vec<EntryObservation>) {
        let memo = self.memo.lock().unwrap_or_else(PoisonError::into_inner);
        into.extend(memo.iter().map(|(path, &state)| EntryObservation {
            path: FilePath(path.to_string_lossy().into()),
            state,
        }));
    }
}

/// Finding 1 and ledger L50 (language half): the memory adapter's `new` reads the given inventory's entries and its
/// completeness, keying by `FilePath` (mirrors `for entry in project_inventory.entries {`
/// @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/memory/adapter.rs:33).
struct GivenProject {
    /// The host's entries; a path given two states is `Unknown`.
    entries: BTreeMap<FilePath, ObservedEntryState>,
    /// Whether a path the host does not give is absent.
    completeness: ProjectInventoryCompleteness,
    /// Every path a lookup answered `Unknown`, for `observed` (finding 7).
    unknown: Mutex<BTreeSet<FilePath>>,
}

/// Builds the memory adapter's project view from the host's inventory, as main's `new` does.
fn given_project(inventory: GivenProjectInventory) -> GivenProject {
    let mut entries = BTreeMap::new();
    for entry in inventory.entries {
        let _: &mut ObservedEntryState = entries
            .entry(entry.path)
            .and_modify(|state| *state = ObservedEntryState::Unknown)
            .or_insert(entry.state);
    }
    GivenProject { entries, completeness: inventory.completeness, unknown: Mutex::new(BTreeSet::new()) }
}

/// Finding 7: a lookup the given inventory cannot answer is `Unknown` and is listed by `observed`, so the kept store
/// declines (mirrors `let state = environment.authority.disk().and_then(|_| entry_kind(observed));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1443).
fn given_state(project: &GivenProject, path: &FilePath) -> ObservedEntryState {
    let state = match project.entries.get(path) {
        Some(&state) => state,
        None if project.completeness == ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
            ObservedEntryState::Missing
        }
        None => ObservedEntryState::Unknown,
    };
    if state == ObservedEntryState::Unknown {
        let _: bool = project.unknown.lock().unwrap_or_else(PoisonError::into_inner).insert(path.clone());
    }
    state
}

/// Ledger L50 (proof): something there that is not a regular file is its own answer (mirrors
/// `Ok(metadata.is_file().then(|| CorpusEntry {` @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:150).
fn m(s: ryo_corpus::PathStat) -> bool {
    matches!(s, ryo_corpus::PathStat::NotAFile)
}

/// Finding 6 and ledger L50: a listed file no read reached is absent only when nothing is there; a directory is not
/// absent (mirrors `.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:34).
fn absent(corpus: &dyn CorpusPort, path: &FilePath) -> bool {
    matches!(corpus.stat(path), Ok(PathStat::Missing))
}

/// Finding 6: a shard's weight is the size a regular file has, zero for any other answer (mirrors
/// `.map_or(0, |m| m.len())` @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:118).
fn weight(corpus: &dyn CorpusPort, path: &FilePath) -> FileSize {
    match corpus.stat(path) {
        Ok(PathStat::Found(found)) => found.stamp.size,
        Ok(PathStat::Missing | PathStat::NotAFile) | Err(_) => FileSize(0),
    }
}

/// Finding 5: the bridge lint hands the project collection asks the corpus alone, as build 139's collection asks
/// `physical` (mirrors `EntryObservation { state: env.physical(Path::new(path.0.as_ref())), path }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:472).
struct CollectionProject<'c> {
    /// The request's corpus value.
    corpus: &'c dyn CorpusPort,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl FileProject for CollectionProject<'_> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        path.to_str().map_or(ObservedEntryState::Unknown, |text| self.corpus.observe_entry(SourcePath(text)))
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Finding 5: the bridge lint hands a file's walk answers a given path `File` and a prefix of one `Directory` before it
/// asks the corpus (mirrors `if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642).
struct WalkProject<'c> {
    /// The request's corpus value.
    corpus: &'c dyn CorpusPort,
    /// The paths given beside the disk.
    supplied: BTreeSet<String>,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl FileProject for WalkProject<'_> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let Some(text) = path.to_str() else { return ObservedEntryState::Unknown };
        if self.supplied.contains(text) {
            return ObservedEntryState::File;
        }
        let prefix = format!("{text}/");
        if self.supplied.range(prefix.clone()..).next().is_some_and(|given| given.starts_with(&prefix)) {
            return ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(SourcePath(text))
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// What lint hands the project about its root (the ledger's `ProjectRoot`, lint's field).
enum ProjectRoot {
    /// The run may read below the root.
    Usable,
    /// Build 139's refusal text.
    Refused(ToolMessage),
}

/// PM ruling R3: lint asks the request's corpus value for its root before the run and words build 139's refusal with the
/// host's text (mirrors `.map_err(|e| format!("unavailable project root {root}: {e}"))?;`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:415).
fn project_root(corpus: &dyn CorpusPort, root: &RootPath) -> ProjectRoot {
    match corpus.root() {
        RootState::Usable => ProjectRoot::Usable,
        RootState::NotADirectory => {
            ProjectRoot::Refused(ToolMessage(format!("project root is not a directory: {}", root.0).into()))
        }
        RootState::Unavailable(reason) => {
            ProjectRoot::Refused(ToolMessage(format!("unavailable project root {}: {}", root.0, reason.0).into()))
        }
    }
}

/// Row 50: execute groups the versions of one path seen under two corpus values by identity, a `HashMap` key (mirrors
/// `if let Some(&i) = inodes.get(&inode) {` @2a207464c:crates/ryo/crates/executor/src/check_session.rs:784).
fn shared_by_identity(versions: Vec<FileVersion>) -> HashMap<FileIdentity, FileVersion> {
    let mut by_identity = HashMap::new();
    for version in versions {
        if let FileOrigin::Disk { identity, .. } = version.stamp.origin {
            let _: &mut FileVersion = by_identity.entry(identity).or_insert(version);
        }
    }
    by_identity
}

/// Finding 2: the separator helper stays a private type's `From` into the language's path (mirrors
/// `pub fn with_separator(text: PlatformPath<'_>, native: NativeSeparator) -> FilePath {`
/// @f4ae3bd802:crates/ryo/crates/values/src/domain/files/service.rs:10).
struct PlatformPath<'a>(&'a str);

impl From<PlatformPath<'_>> for FilePath {
    fn from(path: PlatformPath<'_>) -> Self {
        FilePath(path.0.replace(std::path::MAIN_SEPARATOR, "/").into())
    }
}

/// Decisions 6 and 7: lint holds either factory's value as `Box<dyn CorpusPort>` (the kit is `'static`, L1), and the
/// contract runs over a local implementation (mirrors `let files: Arc<dyn corpus::interface::CorpusPort> = match reading {`
/// @f4ae3bd802:crates/ryo/crates/sdk/src/resources/linter/lint/composition.rs:141).
fn compose(root: RootPath, disk: &DiskCorpus) -> [Box<dyn CorpusPort>; 2] {
    check(disk);
    [
        Box::new(ignore(root, Vec::new(), SkippedDirectories(Vec::new()), InstrumentsOff::new())),
        Box::new(memory(Vec::new(), GivenProjectInventory::default(), InstrumentsOff::new())),
    ]
}
