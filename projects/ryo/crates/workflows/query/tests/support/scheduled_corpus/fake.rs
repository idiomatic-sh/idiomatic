//! Stamped files with path-specific failures injected between admission and scan.
use super::SplitMix64;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    ConsultedAncestor, CorpusEntry, CorpusInput, CorpusInventory, CorpusListing, DeviceNumber,
    DiskMode, FileExecutable, FileIdentity, FileOrigin, FileSize, FileStat, FileVersion,
    InodeNumber, Nanoseconds, OwnedCorpusEntry, OwnedFileBytes, PermissionBits, ReadFailure,
    RequestRoot, RootState, Stamp, StampedEntry,
};
use ryo_language::author::types::{FilePath, ObservedEntryState};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Produce a repeatable disk identity for synthetic reads.
pub(crate) fn disk_origin(inode: InodeNumber, clock: EditClock) -> FileOrigin {
    FileOrigin::Disk {
        identity: FileIdentity {
            device: DeviceNumber::from(1_u64),
            inode,
        },
        modified: Nanoseconds::from(1_000_u64),
        changed: match clock {
            EditClock::StatusChange => Nanoseconds::from(1_000_u64),
            // Windows supplies no status-change time, even on the cold read.
            EditClock::ModifiedOnly => Nanoseconds::from(0_u64),
        },
        mode: DiskMode::Posix(PermissionBits::from(0o644_u32)),
    }
}

/// Which timestamp distinguishes two equal-length versions of the same file.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EditClock {
    StatusChange,
    ModifiedOnly,
}

/// Inventory is immutable during a round. Faults are keyed by path, never by
/// which worker happens to reach the read first.
#[derive(Clone)]
pub(crate) struct ScheduledCorpus {
    pub(crate) files: Arc<BTreeMap<FilePath, FileVersion>>,
    clock: EditClock,
    pub(crate) edited: Arc<AtomicBool>,
    pub(crate) failing: Arc<AtomicBool>,
    pub(crate) denied: FilePath,
    pub(crate) deleted: FilePath,
    pub(crate) broken: FilePath,
    pub(crate) partial: FilePath,
    pub(crate) reads: Arc<AtomicUsize>,
}

impl ScheduledCorpus {
    pub(crate) fn seeded(seed: u64, clock: EditClock) -> Self {
        let mut random = SplitMix64(seed);
        let mut paths: Vec<_> = (0..16 + random.index(12))
            .map(|index| FilePath::from(format!("src/{index:02}.ext")))
            .collect();
        random.shuffle(&mut paths);
        let mut files = BTreeMap::new();
        for (index, path) in paths.iter().enumerate() {
            let source = match index {
                0 => String::from("fn_old"),
                1 => String::from("fn_deleted"),
                2 => String::from("fn_broken("),
                3 => String::from("fn_partial ..."),
                _ => format!("fn_{index} {}", "fn_common ".repeat(random.index(5))),
            };
            let inode = InodeNumber::from(u64::try_from(index + 1).expect("inode"));
            let version = FileVersion {
                bytes: OwnedFileBytes::from(source.as_bytes()),
                stamp: Stamp {
                    origin: disk_origin(inode, clock),
                    size: FileSize::from(u64::try_from(source.len()).expect("size")),
                    executable: FileExecutable::PosixNotExecutable,
                },
            };
            assert!(files.insert(path.clone(), version).is_none());
        }
        Self {
            files: Arc::new(files),
            clock,
            edited: Arc::default(),
            failing: Arc::default(),
            denied: paths[0].clone(),
            deleted: paths[1].clone(),
            broken: paths[2].clone(),
            partial: paths[3].clone(),
            reads: Arc::default(),
        }
    }

    fn version(&self, path: &FilePath) -> FileVersion {
        let mut version = self.files[path].clone();
        if path == &self.denied && self.edited.load(Ordering::SeqCst) {
            version.bytes = OwnedFileBytes::from(b"fn_new".as_slice());
            if let FileOrigin::Disk {
                modified, changed, ..
            } = &mut version.stamp.origin
            {
                let timestamp = match self.clock {
                    EditClock::StatusChange => changed,
                    EditClock::ModifiedOnly => modified,
                };
                *timestamp = Nanoseconds::from(2_000_u64);
            }
        }
        version
    }
}

impl CorpusOutboundPort for ScheduledCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        assert!(matches!(listing, CorpusListing::Walked));
        let entries = self
            .files
            .keys()
            .map(|path| {
                CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                    path: path.clone(),
                    stamp: self.version(path).stamp,
                }))
            })
            .collect();
        Ok(CorpusInventory::Walked(entries))
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let CorpusEntry::Stamped(stamped) = entry else {
            panic!("expected deferred read")
        };
        let path = &stamped.path;
        let _prior = self.reads.fetch_add(1, Ordering::SeqCst);
        if self.failing.load(Ordering::SeqCst) {
            if path == &self.denied {
                return Err(CorpusError::Unreadable {
                    path: path.clone(),
                    reason: ReadFailure::from("permission denied".to_owned()),
                });
            }
            if path == &self.deleted {
                return Err(CorpusError::Missing {
                    path: path.clone(),
                    reason: ReadFailure::from("deleted after admission".to_owned()),
                });
            }
        }
        Ok(self.version(path))
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        if !self.files.contains_key(path) {
            return Ok(FileStat::Missing);
        }
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: self.version(path).stamp,
        }))
    }

    fn root(&self) -> RootState {
        RootState::Usable
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        if self
            .files
            .keys()
            .any(|file| path == Path::new(file.as_ref()))
        {
            ObservedEntryState::File
        } else {
            ObservedEntryState::Missing
        }
    }

    fn consulted_ancestor(&self, _path: &FilePath) -> ConsultedAncestor {
        ConsultedAncestor::Unverifiable
    }

    fn for_root(&self, _root: RequestRoot) -> Self {
        self.clone()
    }
}
