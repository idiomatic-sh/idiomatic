//! Plain data controls and initialization payloads for the narrow per-slot observer service.

use crate::application::pipeline::types::{
    DiskAccess, HeldFile, HeldReadFailure, ObservationCompleteness,
};
use crate::domain::answer_codec::types::ContentDigest;
use crate::domain::route::types::FileIndex;
use core::ops::{Deref, DerefMut};
use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ProjectSearchScope, RootPath,
};
use std::collections::{BTreeMap, BTreeSet};

/// Dynamic rooted disk corpus bound for one slot, or shared host dispatch.
pub(crate) enum SlotDisk<D> {
    /// Request-scoped disk corpus bound to the active slot root.
    Dynamic(D),
    /// Non-dynamic corpus handled through the shared host.
    Shared,
}

/// Per-file scanned content digests passed to
/// [`super::interface::SlotObserverSessionServicePort::set_scanned_digests`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScannedDigests(pub BTreeMap<FileIndex, ContentDigest>);

impl Deref for ScannedDigests {
    type Target = BTreeMap<FileIndex, ContentDigest>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ScannedDigests {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<FileIndex, ContentDigest>> for ScannedDigests {
    fn from(value: BTreeMap<FileIndex, ContentDigest>) -> Self {
        Self(value)
    }
}

/// Lazy read failures accumulated into
/// [`super::interface::SlotObserverSessionServicePort::finish_entries`].
#[repr(transparent)]
#[derive(Default)]
pub(crate) struct WorkerReadFailures(pub BTreeMap<FileIndex, HeldReadFailure>);

impl Deref for WorkerReadFailures {
    type Target = BTreeMap<FileIndex, HeldReadFailure>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for WorkerReadFailures {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<FileIndex, HeldReadFailure>> for WorkerReadFailures {
    fn from(value: BTreeMap<FileIndex, HeldReadFailure>) -> Self {
        Self(value)
    }
}

/// Whether a corpus read performed through [`super::interface::SlotObserverServicePort::read_entry`]
/// should record the `query.query.read` measuring point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadMeasurement {
    /// Record one `query.query.read` span around the deferred shard file read.
    Measured,
    /// Perform the corpus read without recording a `query.query.read` span.
    Unmeasured,
}

/// Mode controlling whether a slot project reader consults overlays before physical disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotProjectPhase {
    /// Direct physical disk observation and lazy stamped disk reads.
    Physical,
    /// Overlay-first and supplied-inventory observation before physical disk.
    Overlay,
}

/// Initialization data for a per-slot project reader.
pub(crate) struct SlotProjectInit<'a> {
    /// Effective root path for this slot (used to scope dynamic disk corpus adapters).
    pub root: &'a RootPath,
    /// Paths supplied via `given_sources` or `beside` overlays.
    pub overlay_paths: &'a BTreeSet<FilePath>,
    /// Supplied entry inventory in input order.
    pub given_inventory: &'a GivenProjectInventory,
    /// Search scope declared on the request.
    pub search_scope: &'a ProjectSearchScope,
    /// Whether physical disk observation is permitted after overlay checks.
    pub disk_access: DiskAccess,
    /// Admitted slot files sorted by path for stamped lazy reads and digest checks.
    pub slot_files: &'a [HeldFile],
}

/// Finalized observation snapshot extracted after a slot finishes executing.
pub(crate) struct FinishedObservations {
    /// Deterministic sorted list of observed `(path, state)` pairs.
    pub entries: Vec<EntryObservation>,
    /// Whether all disk observations were recordable.
    pub completeness: ObservationCompleteness,
}
