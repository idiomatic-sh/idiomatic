//! Partition-hash and edge-index records used by the reusable traversal.
use std::ops::Range;

/// Hash of the complete partition and source; collisions still require row comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VertexHash(pub u64);

/// Unvisited indices in the worker's ordered edge list.
#[derive(Clone, Debug, Default)]
pub(super) struct EdgeRange(pub Range<usize>);

/// One contiguous group of edges for a partition and source.
#[derive(Debug)]
pub(super) struct EdgeRun {
    /// Bucket used to find candidates.
    pub hash: VertexHash,
    /// Range whose first row verifies the full key.
    pub rows: EdgeRange,
}
