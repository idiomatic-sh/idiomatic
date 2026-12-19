//! Plain data controls and initialization payloads for the narrow per-slot observer service.

use crate::application::pipeline::types::{DiskAccess, HeldFile, ObservationCompleteness};
use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ProjectSearchScope, RootPath,
};
use std::collections::BTreeSet;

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
