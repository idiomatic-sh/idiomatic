// Compile probes of outbound/corpus: its listed port used the way the moved adapters and their callers use it.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use ryo_corpus::outbound::corpus::factory::{ignore, memory};
use ryo_corpus::outbound::corpus::interface::CorpusPort;
use ryo_corpus::{
    CorpusEntry, CorpusError, CorpusInput, CorpusInventory, CorpusListing, DeviceNumber, ExecutablePermission,
    FileBytes, FileIdentity, FileOrigin, FileSize, FileVersion, InodeNumber, InputReadFailure, Nanoseconds,
    OwnedCorpusEntry, PathStat, RootState, SkippedDirectories, Stamp, StampedEntry,
};
use ryo_language::{
    Bytes, FilePath, GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness,
    RootPath,
};
use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};

/// Local observation log shared by the test and its injected adapter.
#[derive(Clone, Default)]
struct PointLog(Arc<Mutex<Vec<PointEvent>>>);

/// Store the actual point boundaries and typed answers to check exact traversal behavior.
#[derive(PartialEq, Debug)]
enum PointEvent {
    /// The adapter entered this point.
    Enter(PointName),
    /// Its matching leave carries the actual row counts.
    Leave(PointName, RowsIn, RowsOut),
    /// The adapter supplied this outcome for the point.
    Answer(PointName, OutcomeName),
}

impl Instruments for PointLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().unwrap().push(PointEvent::Enter(point));
        point
    }
    fn leave(&self, point: PointName, rows_in: RowsIn, rows_out: RowsOut) {
        self.0.lock().unwrap().push(PointEvent::Leave(point, rows_in, rows_out));
    }
    fn outcome(&self, point: PointName, answer: OutcomeName) {
        self.0.lock().unwrap().push(PointEvent::Answer(point, answer));
    }
}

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
fn path_of<'a>(entry: &CorpusEntry<'a>) -> &'a FilePath {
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
    beside: Vec<(FilePath, Given)>,
    /// The parallel walker's regular-file metadata results, standing in for its channel (ignore/adapter.rs:106-141).
    walked: Vec<(FilePath, std::fs::Metadata)>,
    /// Every disk lookup `observe_entry` made, for the life of the value.
    memo: Mutex<HashMap<PathBuf, ObservedEntryState>>,
}

impl DiskCorpus {
    /// Finding 7, batch.rs:740. Join the original path to its root for the late open.
    fn below(&self, path: impl AsRef<Path>) -> PathBuf {
        Path::new(self.root.as_ref()).join(path)
    }

    /// ignore/adapter.rs:269. The first supplied occurrence wins when serving content and permission.
    fn supplied(&self, path: &FilePath) -> Option<&Given> {
        self.beside.iter().find(|(given, _)| given == path).map(|(_, value)| value)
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
    InputReadFailure::from(error.to_string())
}

/// Findings 2, 3, 5, 6, 16 and PM ruling R3: the port is implementable in safe Rust by an adapter holding a `Mutex`ed
/// map. Walked consumes fixture results from the walker; the probe exercises the inventory conversion, not traversal.
impl CorpusPort for DiskCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let overlay = self.beside.iter().map(|(path, given)| {
            let size = FileSize::from(u64::try_from(<&[u8]>::from(given.bytes.bytes()).len()).unwrap_or(u64::MAX));
            CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                path: path.clone(),
                stamp: Self::given_stamp(given, size),
            }))
        });
        Ok(match listing {
            CorpusListing::Listed(paths) => CorpusInventory::Listed { paths, overlay: overlay.collect() },
            CorpusListing::Walked => CorpusInventory::Walked(self.walked.iter()
                .filter(|(path, meta)| meta.is_file() && self.supplied(path).is_none())
                .map(|(path, meta)| CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                    path: path.clone(),
                    stamp: stamp_of(meta),
                })))
                .chain(overlay)
                .collect()),
        })
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let path = path_of(&entry);
        if let Some(given) = self.supplied(path) {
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
        let file = std::fs::File::open(self.below(path.as_ref())).map_err(refuse)?;
        let stamp = stamp_of(&file.metadata().map_err(refuse)?);
        let mut bytes = Vec::with_capacity(usize::try_from(u64::from(stamp.size)).unwrap_or(0).saturating_add(1));
        let read = (&file)
            .take(u64::from(stamp.size).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(refuse)?;
        if !agree(&entry, &stamp, FileSize::from(u64::try_from(read).unwrap_or(u64::MAX))) {
            return Err(CorpusError::Unstable { path: path.clone() });
        }
        Ok(FileVersion {
            bytes: FileBytes::from(Bytes::from(bytes)),
            stamp,
        })
    }

    fn root(&self) -> RootState {
        match std::fs::metadata(self.root.as_ref()) {
            Ok(meta) if meta.is_dir() => RootState::Usable,
            Ok(_) => RootState::NotADirectory,
            Err(error) => RootState::Unavailable(host_text(&error)),
        }
    }

    fn stat(&self, path: &FilePath) -> Result<PathStat, CorpusError> {
        if let Some(given) = self.supplied(path) {
            let size = FileSize::from(u64::try_from(<&[u8]>::from(given.bytes.bytes()).len()).unwrap_or(u64::MAX));
            return Ok(PathStat::Found(StampedEntry {
                path: path.clone(),
                stamp: Self::given_stamp(given, size),
            }));
        }
        match std::fs::metadata(self.below(path.as_ref())) {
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

    fn observed(&self, mut visit: impl FnMut(&Path, ObservedEntryState)) {
        let memo = self.memo.lock().unwrap_or_else(PoisonError::into_inner);
        let mut keys: Vec<_> = memo.iter().collect();
        keys.sort_unstable_by_key(|(path, _)| *path);
        for (path, state) in keys {
            visit(path, *state);
        }
    }

    fn executable(&self, path: &FilePath) -> Result<ExecutablePermission, InputReadFailure> {
        if let Some(given) = self.supplied(path) {
            return Ok(given.executable);
        }
        std::fs::metadata(self.below(path.as_ref()))
            .map(|meta| stamp_of(&meta).executable)
            .map_err(|error| host_text(&error))
    }

    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> InputReadFailure {
        match std::fs::File::open(Path::new(root.as_ref()).join(path.as_ref())) {
            Ok(_) => InputReadFailure::from(String::from("cannot read the file")),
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
        let mut text = file.as_ref();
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
            .entry(String::from(entry.path).into_boxed_str())
            .and_modify(|state| *state = ObservedEntryState::Unknown)
            .or_insert(entry.state);
    }
    GivenProject {
        entries,
        files: files.into_iter().map(|file| String::from(file).into_boxed_str()).collect(),
        parents,
        completeness: inventory.completeness,
        unknown: Mutex::new(BTreeSet::new()),
    }
}

/// The memory adapter records a native lookup when its supplied inventory cannot establish the state.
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

/// Finding 20: the separator helper stays a private type's `From` into the language's path (mirrors
/// `pub fn with_separator(text: PlatformPath<'_>, native: NativeSeparator) -> FilePath {`
/// @f4ae3bd802:crates/ryo/crates/values/src/domain/files/service.rs:10).
struct PlatformPath<'a>(&'a str, char);

impl From<PlatformPath<'_>> for FilePath {
    fn from(path: PlatformPath<'_>) -> Self {
        FilePath::from(path.0.replace(path.1, "/"))
    }
}

/// M3.38 and M3.47, sdk/lint/composition.rs:141. The two factory outputs list their own inputs.
fn compose(
    root: RootPath,
    inventory: Arc<GivenProjectInventory>,
    paths: Arc<[FilePath]>,
) -> Result<(), CorpusError> {
    let disk = ignore(root, Vec::new(), SkippedDirectories(Vec::new()), PointLog::default());
    let listing = CorpusListing::Listed(Arc::clone(&paths));
    let CorpusInventory::Listed { paths: listed, overlay } = disk.inventory(listing)? else { unreachable!() };
    assert!(Arc::ptr_eq(&paths, &listed) && overlay.is_empty());
    let owned: GivenProjectInventory = inventory.as_ref().clone();
    let given = memory(Vec::new(), owned, PointLog::default());
    let CorpusInventory::Walked(entries) = given.inventory(CorpusListing::Walked)? else { unreachable!() };
    assert!(entries.is_empty());
    Ok(())
}

/// The disk adapter observes physical paths even when reads use a supplied file under an empty root.
fn physical_overlay(empty_root: RootPath) -> Result<(), CorpusError> {
    let path = FilePath::from("overlay/file".to_owned());
    let given = ryo_corpus::CorpusFile {
        path: path.clone(),
        bytes: FileBytes::from(Bytes::from(vec![7])),
        executable: ExecutablePermission::PosixNotExecutable,
    };
    let disk = ignore(empty_root, vec![given], SkippedDirectories(Vec::new()), PointLog::default());
    for physical in [Path::new("overlay"), Path::new(path.as_ref())] {
        assert_eq!(disk.observe_entry(physical), ObservedEntryState::Missing);
    }
    let version = disk.read(CorpusEntry::Listed(&path))?;
    assert_eq!(<&[u8]>::from(version.bytes.bytes()), &[7]);
    Ok(())
}

/// The observation visitor lends the native key and its memoized state, including a non-text path.
fn native_receipt(corpus: &DiskCorpus) {
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(std::ffi::OsStr::from_bytes(&[0xff]));
    for _ in 0..2 {
        assert_eq!(corpus.observe_entry(path), ObservedEntryState::Unknown);
    }
    let mut matches = 0;
    corpus.observed(|key, state| {
        if key == path {
            assert_eq!(state, ObservedEntryState::Unknown);
            matches += 1;
        }
    });
    assert_eq!(matches, 1);
}

/// Finding 17, walk.rs:44 and core/src/cases.rs:85. Format the typed failure returned by a corpus operation.
fn format_failure(error: CorpusError) -> String {
    fn bounds<T: std::error::Error + PartialEq>(value: T) -> String {
        value.to_string()
    }
    bounds(error)
}

/// M2.68, batch.rs:740. Compare an independently successful open with the actual adapter answer.
fn open_detail(corpus: &DiskCorpus, path: &FilePath) -> std::io::Result<bool> {
    let _opened = std::fs::File::open(corpus.below(path.as_ref()))?;
    Ok(corpus.missing_contribution(&corpus.root, path).as_ref() == "cannot read the file")
}

/// Finding 20, values/domain/files/service_test.rs:47-59. Production and synthetic separators share one conversion.
fn separators(text: &str) -> [FilePath; 3] {
    [std::path::MAIN_SEPARATOR, '/', '\\'].map(|separator| PlatformPath(text, separator).into())
}

/// Finding 10, ignore/adapter.rs:106. Only Walked emits the privately converted walk point.
fn walk_point(root: RootPath) -> Result<(), CorpusError> {
    let log = PointLog::default();
    let disk = ignore(root, vec![], SkippedDirectories(vec![]), log.clone());
    let point = PointName::from("corpus.inventory.walk");
    let seen = || log.0.lock().unwrap().iter().filter(|e| **e == PointEvent::Enter(point)).count();
    disk.inventory(CorpusListing::Listed(Arc::from([])))?;
    assert_eq!(seen(), 0);
    disk.inventory(CorpusListing::Walked)?;
    assert_eq!(seen(), 1);
    assert_eq!(log.0.lock().unwrap().iter().filter(|e| matches!(e, PointEvent::Leave(p, _, _) if *p == point)).count(), 1);
    Ok(())
}

/// Findings 1 and 2, sdk/lint/walk.rs:28. Reuse the listing and read each original occurrence without cloning paths.
fn listed_reads(corpus: &impl CorpusPort, paths: Arc<[FilePath]>) -> Result<Vec<FileVersion>, CorpusError> {
    let listing = CorpusListing::Listed(Arc::clone(&paths));
    assert_eq!(listing.clone(), listing);
    let CorpusInventory::Listed { paths: shared, overlay } = corpus.inventory(listing)? else { unreachable!() };
    assert!(Arc::ptr_eq(&paths, &shared));
    assert!(overlay.is_empty());
    shared.iter().map(|path| corpus.read(CorpusEntry::Listed(path))).collect()
}

/// Finding 4, replay/batch.rs:740-743. Collect the originating slot's fresh open detail through the erased port.
fn late_detail(corpus: &dyn CorpusPort, root: &RootPath, path: &FilePath) -> String {
    corpus.missing_contribution(root, path).into()
}

/// Each memory adapter observes its own inventory and records its unknown paths.
fn given_observations(path: &Path) {
    let partial = GivenProjectInventory::default();
    let complete = GivenProjectInventory {
        entries: vec![],
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let inventories = [(partial, ObservedEntryState::Unknown), (complete, ObservedEntryState::Missing)];
    for (inventory, expected) in inventories {
        let corpus = memory(vec![], inventory, PointLog::default());
        assert_eq!(corpus.observe_entry(path), expected);
        let mut proof = Vec::new();
        corpus.observed(|key, state| proof.push((key.to_owned(), state)));
        if expected == ObservedEntryState::Unknown {
            assert_eq!(proof, [(path.to_owned(), expected)]);
        } else {
            assert!(proof.is_empty());
        }
    }
}

/// Finding 9, memory/adapter.rs:89-124. Enumerate duplicates, then read the first one's bytes and permission.
fn duplicate_files(path: FilePath) -> Result<(), CorpusError> {
    let make = |bytes: Vec<u8>, executable| ryo_corpus::CorpusFile {
        path: path.clone(), bytes: FileBytes::from(Bytes::from(bytes)), executable,
    };
    let files = vec![make(vec![1], ExecutablePermission::PosixExecutable),
                     make(vec![2, 3], ExecutablePermission::PosixNotExecutable)];
    let corpus = memory(files, GivenProjectInventory::default(), PointLog::default());
    let CorpusInventory::Walked(entries) = corpus.inventory(CorpusListing::Walked)? else { unreachable!() };
    let sizes: Vec<_> = entries.iter().map(|input| {
        let CorpusInput::Available(entry) = input else { unreachable!() };
        let CorpusEntry::Stamped(entry) = entry.as_entry() else { unreachable!() };
        assert_eq!(entry.path, path);
        u64::from(entry.stamp.size)
    }).collect();
    assert_eq!(sizes, [1, 2]);
    assert!(matches!(corpus.executable(&path), Ok(ExecutablePermission::PosixExecutable)));
    let first = corpus.read(CorpusEntry::Listed(&path))?;
    assert_eq!(<&[u8]>::from(first.bytes.bytes()), &[1]);
    let PathStat::Found(entry) = corpus.stat(&path)? else { unreachable!() };
    assert_eq!(u64::from(entry.stamp.size), 1);
    assert_eq!(entry.stamp.executable, ExecutablePermission::PosixExecutable);
    Ok(())
}
