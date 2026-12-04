// Compile probes of outbound/corpus: its listed port used the way the moved adapters and their callers use it.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ryo_corpus::outbound::corpus::factory::{ignore, memory};
use ryo_corpus::outbound::corpus::fixtures::contract::check;
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use ryo_corpus::{
    CorpusEntry, CorpusError, CorpusInput, CorpusInventory, CorpusListing, DeviceNumber, ExecutablePermission,
    FileBytes, FileIdentity, FileOrigin, FileSize, FileVersion, InodeNumber, InputReadFailure, Nanoseconds,
    PathStat, RootState, SkippedDirectories, Stamp, StampedEntry,
};
use ryo_language::{
    Bytes, FilePath, FileProject, GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness,
    ProjectSearchScope, RootPath, ToolMessage,
};
use ryo_measure::InstrumentsOff;

/// Finding 14, check_session.rs:782 and request_answers.rs:39. Nanoseconds since 1970 from the seconds and nanoseconds the host gives, zero for a time before it.
fn since_epoch(seconds: i64, nanos: i64) -> Nanoseconds {
    if seconds < 0 {
        return Nanoseconds::from(0);
    }
    Nanoseconds::from(
        u64::try_from(seconds)
            .unwrap_or(0)
            .saturating_mul(1_000_000_000)
            .saturating_add(u64::try_from(nanos).unwrap_or(0)),
    )
}

/// Findings 2, 14 and 18: the stamp of a disk file is a private function of the ignore adapter, never a public
/// `From<&std::fs::Metadata>`, and it reads the unix metadata with no platform arm (mirrors
/// `let inode = (meta.dev(), meta.ino(), src.environment.as_ref().map(|e| &e.id));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:783).
fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        origin: FileOrigin::Disk {
            identity: FileIdentity {
                device: DeviceNumber::from(meta.dev()),
                inode: InodeNumber::from(meta.ino()),
            },
            modified: since_epoch(meta.mtime(), meta.mtime_nsec()),
            mode: ryo_corpus::DiskMode::Posix(meta.mode().into()),
            changed: since_epoch(meta.ctime(), meta.ctime_nsec()),
        },
        size: FileSize::from(meta.len()),
        executable: if meta.mode() & 0o111 != 0 {
            ExecutablePermission::PosixExecutable
        } else {
            ExecutablePermission::PosixNotExecutable
        },
    }
}

/// Finding 4: the restated stability rows compare the entry's own stamp (a walked or stat'ed entry) with the read's one
/// `fstat`, and the bytes read with the size it gave (mirrors `if before == after && read.0 == before.size.0 {`
/// @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:234).
fn agree(entry: &CorpusEntry, read: &Stamp, bytes: FileSize) -> bool {
    let same = match entry {
        CorpusEntry::Stamped(found) => found.stamp == *read,
        CorpusEntry::Listed(_) => true,
    };
    same && bytes == read.size
}

/// Read helper, ignore/adapter.rs:269. The path an entry names, listed or stamped.
fn path_of(entry: &CorpusEntry) -> &FilePath {
    match entry {
        CorpusEntry::Listed(path) => path,
        CorpusEntry::Stamped(found) => &found.path,
    }
}

/// Finding 1, ignore/adapter.rs:269. A file given beside the disk: its bit and its shared bytes.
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
    /// The parallel walker's regular-file metadata results, standing in for its channel (ignore/adapter.rs:106-141).
    walked: Vec<(FilePath, std::fs::Metadata)>,
    /// Every disk lookup `observe_entry` made, for the life of the value.
    memo: Mutex<HashMap<PathBuf, ObservedEntryState>>,
}

impl DiskCorpus {
    /// Finding 7, batch.rs:740. Join the original path to its root for the late open.
    fn below(&self, path: impl AsRef<Path>) -> PathBuf {
        Path::new(&*self.root.0).join(path)
    }

    /// Finding 18, check_session.rs:778. The stamp of a given file: no inode, no dates.
    fn given_stamp(given: &Given, size: FileSize) -> Stamp {
        Stamp {
            origin: FileOrigin::Given,
            size,
            executable: given.executable,
        }
    }
}

/// Finding 7, batch.rs:740. The host's text of an I/O error.
fn host_text(error: &std::io::Error) -> InputReadFailure {
    InputReadFailure(error.to_string().into())
}

/// Findings 2, 3, 5, 6, 16 and PM ruling R3: the port is implementable in safe Rust by an adapter holding a `Mutex`ed
/// map. Walked consumes fixture results from the walker; the probe exercises the inventory conversion, not traversal.
impl CorpusPort for DiskCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let mut entries: Vec<CorpusInput> = match listing {
            CorpusListing::Walked => self
                .walked
                .iter()
                .filter(|(path, meta)| meta.is_file() && !self.beside.contains_key(path))
                .map(|(path, meta)| {
                    CorpusInput::Available(CorpusEntry::Stamped(StampedEntry {
                        path: path.clone(),
                        stamp: stamp_of(meta),
                    }))
                })
                .collect(),
            CorpusListing::Listed(paths) => paths
                .iter()
                .filter(|path| !self.beside.contains_key(*path))
                .map(|path| CorpusInput::Available(CorpusEntry::Listed(path.clone())))
                .collect(),
        };
        entries.extend(self.beside.iter().map(|(path, given)| {
            let size = FileSize::from(u64::try_from(<&[u8]>::from(given.bytes.bytes()).len()).unwrap_or(u64::MAX));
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
            let size = FileSize::from(u64::try_from(<&[u8]>::from(given.bytes.bytes()).len()).unwrap_or(u64::MAX));
            return Ok(FileVersion {
                bytes: given.bytes.clone(),
                stamp: Self::given_stamp(given, size),
            });
        }
        let refuse = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => CorpusError::Missing {
                path: path.clone(),
                reason: host_text(&error),
            },
            _ => CorpusError::Unreadable {
                path: path.clone(),
                reason: host_text(&error),
            },
        };
        let file = std::fs::File::open(self.below(&*path.0)).map_err(refuse)?;
        let stamp = stamp_of(&file.metadata().map_err(refuse)?);
        let mut bytes = Vec::with_capacity(usize::try_from(u64::from(stamp.size)).unwrap_or(0).saturating_add(1));
        let read = (&file)
            .take(u64::from(stamp.size).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(refuse)?;
        if !agree(entry, &stamp, FileSize::from(u64::try_from(read).unwrap_or(u64::MAX))) {
            return Err(CorpusError::Unstable { path: path.clone() });
        }
        Ok(FileVersion {
            bytes: FileBytes::from(Bytes(bytes)),
            stamp,
        })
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
            let size = FileSize::from(u64::try_from(<&[u8]>::from(given.bytes.bytes()).len()).unwrap_or(u64::MAX));
            return Ok(PathStat::Found(StampedEntry {
                path: path.clone(),
                stamp: Self::given_stamp(given, size),
            }));
        }
        match std::fs::metadata(self.below(&*path.0)) {
            Ok(meta) if meta.is_file() => Ok(PathStat::Found(StampedEntry {
                path: path.clone(),
                stamp: stamp_of(&meta),
            })),
            Ok(meta) => Ok(PathStat::NotAFile(meta.len().into())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PathStat::Missing),
            Err(error) => Err(CorpusError::Unreadable {
                path: path.clone(),
                reason: host_text(&error),
            }),
        }
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let mut memo = self.memo.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(&state) = memo.get(path) {
            return state;
        }
        let state = match path.to_str().map(|text| std::fs::metadata(self.below(text))) {
            None => ObservedEntryState::Unknown,
            Some(Ok(meta)) if meta.is_file() => ObservedEntryState::File,
            Some(Ok(meta)) if meta.is_dir() => ObservedEntryState::Directory,
            Some(Ok(_)) => ObservedEntryState::Other,
            Some(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => ObservedEntryState::Missing,
            Some(Err(_)) => ObservedEntryState::Unknown,
        };
        let _ = memo.insert(path.to_owned(), state);
        state
    }

    fn observed(&self, visit: &mut dyn FnMut(&Path, ObservedEntryState)) {
        let memo = self.memo.lock().unwrap_or_else(PoisonError::into_inner);
        let mut keys: Vec<_> = memo.iter().collect();
        keys.sort_unstable_by_key(|(path, _)| *path);
        for (path, state) in keys {
            visit(path, *state);
        }
    }

    fn missing_contribution(&self, path: &FilePath) -> InputReadFailure {
        match std::fs::File::open(self.below(&*path.0)) {
            Ok(_) => InputReadFailure("cannot read the file".into()),
            Err(error) => host_text(&error),
        }
    }
}

/// Finding 1 and ledger L50 (language half): the memory adapter's `new` reads the given inventory's entries and its
/// completeness, keying by `FilePath` (mirrors `for entry in project_inventory.entries {`
/// @f4ae3bd802:crates/ryo/crates/core/src/outbound/corpus/adapters/memory/adapter.rs:33).
struct GivenProject {
    /// The host's entries; a path given two states is `Unknown`.
    entries: BTreeMap<Box<str>, ObservedEntryState>,
    /// Known source files and derived parent directories (memory/adapter.rs:33-58).
    files: BTreeSet<Box<str>>,
    /// Parents proven by files or positive evidence.
    parents: BTreeSet<Box<str>>,
    /// Whether a path the host does not give is absent.
    completeness: ProjectInventoryCompleteness,
    /// Every path a lookup answered `Unknown`, for `observed` (finding 7).
    unknown: Mutex<BTreeSet<PathBuf>>,
}

/// Finding 14, memory/adapter.rs:33-78. Builds the memory adapter's project view from the host's inventory, as main's `new` does.
fn given_project(files: BTreeSet<FilePath>, inventory: GivenProjectInventory) -> GivenProject {
    let mut entries = BTreeMap::new();
    let mut parents = BTreeSet::new();
    let mut add_parents = |file: &FilePath| {
        let mut text = file.0.as_ref();
        while let Some((parent, _)) = text.rsplit_once('/') {
            if parent.is_empty() {
                break;
            }
            parents.insert(Box::<str>::from(parent));
            text = parent;
        }
    };
    for file in &files {
        add_parents(file);
    }
    for entry in inventory.entries {
        if matches!(
            entry.state,
            ObservedEntryState::File | ObservedEntryState::Directory | ObservedEntryState::Other
        ) {
            add_parents(&entry.path);
        }
        let _: &mut ObservedEntryState = entries
            .entry(entry.path.0)
            .and_modify(|state| *state = ObservedEntryState::Unknown)
            .or_insert(entry.state);
    }
    GivenProject {
        entries,
        files: files.into_iter().map(|file| file.0).collect(),
        parents,
        completeness: inventory.completeness,
        unknown: Mutex::new(BTreeSet::new()),
    }
}

/// Finding 7: a lookup the given inventory cannot answer is `Unknown` and is listed by `observed`, so the kept store
/// declines (mirrors `let state = environment.authority.disk().and_then(|_| entry_kind(observed));`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/stored.rs:1443).
fn given_state(project: &GivenProject, native: &Path) -> ObservedEntryState {
    let Some(text) = native.to_str() else {
        project
            .unknown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(native.to_owned());
        return ObservedEntryState::Unknown;
    };
    let path = text;
    let supplied = project.entries.get(path);
    let file = project.files.contains(path);
    let parent = project.parents.contains(path);
    let state = match supplied {
        _ if file && parent => ObservedEntryState::Unknown,
        state if file || parent => {
            let known = if file {
                ObservedEntryState::File
            } else {
                ObservedEntryState::Directory
            };
            if state.is_none_or(|v| *v == known) {
                known
            } else {
                ObservedEntryState::Unknown
            }
        }
        Some(&state) => state,
        None if project.completeness == ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
            ObservedEntryState::Missing
        }
        None => ObservedEntryState::Unknown,
    };
    if state == ObservedEntryState::Unknown {
        let _: bool = project
            .unknown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(native.to_owned());
    }
    state
}

/// Ledger L50 (proof): something there that is not a regular file is its own answer (mirrors
/// `Ok(metadata.is_file().then(|| CorpusEntry {` @2a207464c:crates/ryo/crates/core/src/outbound/corpus/adapters/ignore/adapter.rs:150).
fn m(s: ryo_corpus::PathStat) -> bool {
    matches!(s, ryo_corpus::PathStat::NotAFile(_))
}

/// Finding 6 and ledger L50: a listed file no read reached is absent only when nothing is there; a directory is not
/// absent (mirrors `.is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound),`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/replay/closed_workers.rs:34).
fn absent(corpus: &dyn CorpusPort, path: &FilePath) -> bool {
    matches!(corpus.stat(path), Ok(PathStat::Missing))
}

/// Finding 6: a shard's weight is the metadata length, including non-files, zero on missing or error (mirrors
/// `.map_or(0, |m| m.len())` @2a207464c:crates/ryo/crates/executor/src/check_session/worker.rs:118).
fn weight(corpus: &dyn CorpusPort, path: &FilePath) -> FileSize {
    match corpus.stat(path) {
        Ok(PathStat::Found(found)) => found.stamp.size,
        Ok(PathStat::NotAFile(size)) => size,
        Ok(PathStat::Missing) | Err(_) => FileSize::from(0),
    }
}

/// Findings 3, 8 and 21: the bridge lint hands the project collection asks the corpus alone, as build 139's collection asks
/// `physical` (mirrors `EntryObservation { state: env.physical(Path::new(path.0.as_ref())), path }`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:472).
struct CollectionProject<'c, C: CorpusPort> {
    /// The request's corpus value.
    corpus: &'c C,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl<C: CorpusPort> FileProject for CollectionProject<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        self.corpus.observe_entry(path)
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Findings 3, 8 and 21: the bridge lint hands a file's walk answers a given path `File` and a prefix of one `Directory` before it
/// asks the corpus (mirrors `if self.supplied.range(prefix.clone()..).next().is_some_and(|p| p.starts_with(&prefix)) {`
/// @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:642).
struct WalkProject<'c, C: CorpusPort> {
    /// The request's corpus value.
    corpus: &'c C,
    /// The paths given beside the disk.
    supplied: BTreeSet<String>,
    /// The request's search scope.
    scope: ProjectSearchScope,
}

impl<C: CorpusPort> FileProject for WalkProject<'_, C> {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let Some(text) = path.to_str() else {
            return self.corpus.observe_entry(path);
        };
        if self.supplied.contains(text) {
            return ObservedEntryState::File;
        }
        let prefix = format!("{text}/");
        if self
            .supplied
            .range(prefix.clone()..)
            .next()
            .is_some_and(|given| given.starts_with(&prefix))
        {
            return ObservedEntryState::Directory;
        }
        self.corpus.observe_entry(path)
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
        RootState::NotADirectory => ProjectRoot::Refused(ToolMessage(
            format!("project root is not a directory: {}", root.0).into(),
        )),
        RootState::Unavailable(reason) => ProjectRoot::Refused(ToolMessage(
            format!("unavailable project root {}: {}", root.0, reason.0).into(),
        )),
    }
}

/// Finding 14, check_session.rs:783-789. Test the inode/environment key before reading a grouped disk version.
fn shared_by_identity<C: CorpusPort>(
    corpus: &C,
    found: StampedEntry,
    environment: Option<usize>,
    held: &mut HashMap<(FileIdentity, Option<usize>), FileVersion>,
) -> Result<(), CorpusError> {
    if let FileOrigin::Disk { identity, .. } = found.stamp.origin {
        if let std::collections::hash_map::Entry::Vacant(slot) = held.entry((identity, environment)) {
            slot.insert(corpus.read(&CorpusEntry::Stamped(found))?);
        }
    }
    Ok(())
}

/// Finding 20: the separator helper stays a private type's `From` into the language's path (mirrors
/// `pub fn with_separator(text: PlatformPath<'_>, native: NativeSeparator) -> FilePath {`
/// @f4ae3bd802:crates/ryo/crates/values/src/domain/files/service.rs:10).
struct PlatformPath<'a>(&'a str, char);

impl From<PlatformPath<'_>> for FilePath {
    fn from(path: PlatformPath<'_>) -> Self {
        FilePath(path.0.replace(path.1, "/").into())
    }
}

/// M3.38 and M3.47, sdk/lint/composition.rs:141. The generic contract accepts both unboxed factory outputs.
fn compose(
    root: RootPath,
    inventory: Arc<GivenProjectInventory>,
    paths: Arc<[FilePath]>,
) -> Result<(), CorpusError> {
    let disk = ignore(root, Vec::new(), SkippedDirectories(Vec::new()), InstrumentsOff::new());
    let listing = CorpusListing::Listed(Arc::clone(&paths));
    disk.inventory(listing)?;
    let owned: GivenProjectInventory = inventory.as_ref().clone();
    let given = memory(Vec::new(), owned, InstrumentsOff::new());
    check(&given);
    check(&disk);
    Ok(())
}

/// Findings 3, 8, 9 and 21, project.rs:603-625. Two native hits and a borrowed non-text receipt decline.
fn native_receipt(corpus: &DiskCorpus, scope: ProjectSearchScope) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(std::ffi::OsStr::from_bytes(&[0xff]));
    let bridge = CollectionProject { corpus, scope };
    let project: &dyn FileProject = &bridge;
    let first = project.entry(path);
    let second = project.entry(path);
    let mut declines = false;
    corpus.observed(&mut |key, state| {
        if key == path && key.to_str().is_none() && state == ObservedEntryState::Unknown {
            declines = true;
        }
    });
    first == second && declines
}

/// Finding 17, walk.rs:44 and core/src/cases.rs:85. A dependent with fixtures formats and compares a typed failure.
fn external_contract(error: CorpusError) -> String {
    fn bounds<T: std::error::Error + PartialEq>(value: T) -> String {
        value.to_string()
    }
    let fake = ryo_corpus::outbound::corpus::fixtures::fake::CorpusFake::default();
    check(&fake);
    format!("{fake:?} {}", bounds(error))
}

/// M2.68, batch.rs:740. Compare an independently successful open with the actual adapter answer.
fn open_detail(corpus: &DiskCorpus, path: &FilePath) -> std::io::Result<bool> {
    let _opened = std::fs::File::open(corpus.below(&*path.0))?;
    Ok(&*corpus.missing_contribution(path).0 == "cannot read the file")
}

/// Finding 18, check_session.rs:791-799 and kept.rs:392. Project both key inputs from the same native mode.
fn modes(stamp: Stamp) -> Option<(u32, u32)> {
    if let FileOrigin::Disk {
        mode: ryo_corpus::DiskMode::Posix(bits),
        ..
    } = stamp.origin
    {
        let mode = u32::from(bits);
        return Some((mode, mode & 0o111));
    }
    None
}

/// Finding 20, values/domain/files/service_test.rs:47-59. Production and synthetic separators share one conversion.
fn separators(text: &str) -> [FilePath; 3] {
    [std::path::MAIN_SEPARATOR, '/', '\\'].map(|separator| PlatformPath(text, separator).into())
}

/// M1.5 and M2.113. Exercise measured names and the borrowed file-byte view (values/domain/files/types.rs).
fn wrappers(bytes: &[u8]) -> (&[u8], &'static str) {
    let view = ryo_language::ByteSlice::from(bytes);
    let name: ryo_measure::PointName = ryo_corpus::CorpusPoint::Read.into();
    (view.into(), name.into())
}

/// M2.113, language fixture words. The const constructor supports a statically named expected text.
const fn fixture_name() -> ryo_language::contract::ExpectedText {
    ryo_language::contract::name(ryo_language::contract::ExpectedName::literal(b"name"))
}

/// M1.5, corpus point names. The literal constructor is usable in the const fixture table.
const WALK: ryo_measure::PointName = ryo_measure::PointName::literal(b"language.walk");

/// Finding 2 and M2.98, worker.rs:117-122. Apply the actual max and saturating multiplication to the metadata length.
fn shard_weight(corpus: &dyn CorpusPort, path: &FilePath, bindings: u64) -> u64 {
    let bytes: u64 = u64::from(weight(corpus, path));
    bytes.max(1).saturating_mul(bindings.max(1))
}

/// Findings 14 and 18, check_session.rs:799. Distinguish supplied permission, disk mask and environment before bytes.
fn same_content(a: &FileVersion, env_a: Option<usize>, b: &FileVersion, env_b: Option<usize>) -> bool {
    let permission = |version: &FileVersion| match version.stamp.origin {
        FileOrigin::Given => (Some(version.stamp.executable), None),
        FileOrigin::Disk {
            mode: ryo_corpus::DiskMode::Posix(bits),
            ..
        } => (None, Some(u32::from(bits) & 0o111)),
        FileOrigin::Disk {
            mode: ryo_corpus::DiskMode::Unsupported,
            ..
        } => (None, None),
    };
    a.stamp.size == b.stamp.size
        && permission(a) == permission(b)
        && env_a == env_b
        && <&[u8]>::from(a.bytes.bytes()) == <&[u8]>::from(b.bytes.bytes())
}
