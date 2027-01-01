//! Adapter-private plain data types for the packed disk warm-cache adapter.

use super::constants::CACHE_DISK_POINT;
use crate::outbound::cache::types::{BatchToken, CacheKey, CachedOutcome, ReplayToken, SpillToken};
use instrumentation::PointName;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;

/// Optional active spill file reference without using bare `Option`.
#[derive(Clone, Copy)]
pub(super) enum SpillFileRef<'a> {
    /// No pending entries were spilled to disk.
    Absent,
    /// One or more pending entries reside in this open spill file.
    Active(&'a File),
}

/// Monotonic sequence number preventing concurrent temporary file name collisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TempFileSeq(pub(super) u64);

/// Byte offset inside a packed cache or spill file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DiskOffset(pub(super) u64);

/// Exact byte length of an encoded entry or spilled outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct DiskByteLen(pub(super) usize);

/// Wire outcome tag byte (`0` rejected, `1` accepted).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct OutcomeTag(pub(super) u8);

/// Encoded hit record count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct RecordCount(pub(super) u32);

/// Count of records stored in a spilled outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SpilledRecordCount(pub(super) usize);

/// Lightweight on-disk entry index pointer stored in RAM instead of decoded hit vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DiskEntryRef {
    /// Byte offset from the start of the `.ryocache` file where this entry begins.
    pub(super) offset: DiskOffset,
    /// Exact encoded byte length of this entry.
    pub(super) len: DiskByteLen,
    /// Outcome tag (`TAG_REJECTED` or `TAG_ACCEPTED`).
    pub(super) tag: OutcomeTag,
    /// Byte offset where the hit records begin.
    pub(super) hits_offset: DiskOffset,
    /// Exact number of encoded `DirectHit` records.
    pub(super) hit_count: RecordCount,
    /// Byte offset where the diagnostic span records begin.
    pub(super) diags_offset: DiskOffset,
    /// Exact number of encoded diagnostic `ByteSpan` records.
    pub(super) diag_count: RecordCount,
}

/// Pointer into a temporary spill file holding raw encoded outcome bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpilledOutcomeRef {
    /// Outcome tag (`TAG_REJECTED` or `TAG_ACCEPTED`).
    pub(super) tag: OutcomeTag,
    /// Exact byte offset inside the spill file where the raw encoded outcome starts.
    pub(super) offset: DiskOffset,
    /// Exact byte length of the raw encoded outcome.
    pub(super) byte_len: DiskByteLen,
    /// Exact hit count stored in this spilled outcome.
    pub(super) hit_count: SpilledRecordCount,
    /// Exact diagnostic count stored in this spilled outcome.
    pub(super) diag_count: SpilledRecordCount,
}

/// Pending warm-cache update waiting to be merged on flush (in-memory or disk-spilled).
#[derive(Clone, Debug)]
pub(super) enum PendingOutcome {
    /// Small/medium update kept in memory until flush.
    InMemory(CachedOutcome),
    /// High-hit update spilled to the temporary spill file to bound peak RAM.
    Spilled(SpilledOutcomeRef),
}

/// One staged `(key, outcome)` pair recorded by a worker before flush.
#[derive(Clone, Debug)]
pub(super) struct StagedEntry {
    /// Content-addressed key for this file.
    pub(super) key: CacheKey,
    /// Staged in-memory or spilled outcome.
    pub(super) outcome: PendingOutcome,
}

/// Pair of `(hit_count, diag_count)` used for wire-size accounting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OutcomeCounts {
    /// Number of hits.
    pub(super) hits: SpilledRecordCount,
    /// Number of diagnostic spans.
    pub(super) diags: SpilledRecordCount,
}

/// Single-lock registry state holding all open batches, staged updates, replay cursors, and spills.
#[derive(Debug)]
pub(super) struct SessionRegistry<B, P, R, S> {
    /// Active open batch metadata keyed by [`BatchToken`], bounded by `ACTIVE_CACHE_SESSIONS`.
    pub(super) batches: BTreeMap<BatchToken, B>,
    /// Synchronized staged live updates keyed by [`BatchToken`].
    pub(super) pending: BTreeMap<BatchToken, P>,
    /// Active pull-based replay cursors keyed by [`ReplayToken`], bounded by `ACTIVE_CACHE_SESSIONS`.
    pub(super) replays: BTreeMap<ReplayToken, R>,
    /// Active per-file streaming hit-spill writers keyed by [`SpillToken`], bounded by `ACTIVE_CACHE_SESSIONS`.
    pub(super) spills: BTreeMap<SpillToken, S>,
    /// Instance-scoped monotonic sequence counter for tokens and temporary files.
    pub(super) next_seq: TempFileSeq,
}

/// Bounded concurrent session registry guarded by a single mutex (`ACTIVE_CACHE_SESSIONS`).
#[derive(Debug)]
pub(super) struct ActiveCacheSessions<B, P, R, S> {
    /// Single mutex guarding all four session maps and the monotonic sequence counter.
    pub(super) registry: Mutex<SessionRegistry<B, P, R, S>>,
}

/// Count of symbolic link hops followed during one bounded containment-checked disk traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct SymlinkHops(pub(super) usize);

/// Pending path component step evaluated during bounded containment-checked disk traversal.
pub(super) enum PendingPathStep {
    /// One normal path segment (`foo`, `bar.rs`).
    Normal(OsString),
    /// One parent traversal (`..`) expanded from an in-root symbolic link target.
    Parent,
    /// Terminal directory requirement preserved from trailing `/` or `/.` (or `.`).
    RequireDir,
}

/// Outcome of validating and containment-checking a repository-relative disk path under `root`.
pub(super) enum ResolvedDiskPath {
    /// Target exists strictly inside canonicalized `root` at this canonical path.
    Present(PathBuf),
    /// Target does not exist on disk while its existing ancestor (and any dangling symlink target) stays inside `root`.
    Missing,
}

/// Closed instrumentation point vocabulary for the packed disk warm-cache adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CacheDiskPoint {
    /// Opening or loading a packed `.ryocache` batch session.
    OpenBatch,
}

impl From<CacheDiskPoint> for PointName {
    fn from(point: CacheDiskPoint) -> Self {
        match point {
            CacheDiskPoint::OpenBatch => {
                instrumentation::point_literal(CACHE_DISK_POINT.as_bytes())
            }
        }
    }
}
