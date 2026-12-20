//! Plain data types for file overlays and shard routing.
use crate::domain::admit::types::HostRelation;
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use instrumentation::PointName;
use ryo_engine::scan::types::ExecutablePermission;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use std::collections::BTreeMap;

/// Deterministic weighted shards returned by [`super::interface::RouteServicePort::pack_shards`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PackedShards(pub Vec<Shard>);

impl Deref for PackedShards {
    type Target = Vec<Shard>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PackedShards {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Shard>> for PackedShards {
    fn from(value: Vec<Shard>) -> Self {
        Self(value)
    }
}

impl From<PackedShards> for Vec<Shard> {
    fn from(value: PackedShards) -> Self {
        value.0
    }
}

/// Caller-supplied host relations passed to [`super::interface::RouteServicePort::build_request_hosts`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostRelations(pub Vec<HostRelation>);

impl Deref for HostRelations {
    type Target = Vec<HostRelation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<Vec<HostRelation>> for HostRelations {
    fn from(value: Vec<HostRelation>) -> Self {
        Self(value)
    }
}

impl From<HostRelations> for Vec<HostRelation> {
    fn from(value: HostRelations) -> Self {
        value.0
    }
}

/// Mapping from canonical repository file paths to assigned [`FileId`]s passed to
/// [`super::interface::RouteServicePort::build_request_hosts`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FilePathIndex(pub BTreeMap<FilePath, FileId>);

impl Deref for FilePathIndex {
    type Target = BTreeMap<FilePath, FileId>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<BTreeMap<FilePath, FileId>> for FilePathIndex {
    fn from(value: BTreeMap<FilePath, FileId>) -> Self {
        Self(value)
    }
}

impl From<FilePathIndex> for BTreeMap<FilePath, FileId> {
    fn from(value: FilePathIndex) -> Self {
        value.0
    }
}

/// Owned UTF-8 source text supplied in memory for a case or overlay file.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourceText(pub String);

impl From<String> for SourceText {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for SourceText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<SourceText> for String {
    #[inline]
    fn from(value: SourceText) -> Self {
        value.0
    }
}

impl AsRef<str> for SourceText {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for SourceText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Zero-based file ordinal in a call's effective file list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FileIndex(pub usize);

impl From<usize> for FileIndex {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<FileIndex> for usize {
    #[inline]
    fn from(value: FileIndex) -> Self {
        value.0
    }
}

/// Observed or supplied file byte length used for shard weighting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ByteLength(pub u64);

impl From<u64> for ByteLength {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<ByteLength> for u64 {
    #[inline]
    fn from(value: ByteLength) -> Self {
        value.0
    }
}

/// Number of distinct rule bindings enabled for a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BindingCount(pub usize);

impl From<usize> for BindingCount {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<BindingCount> for usize {
    #[inline]
    fn from(value: BindingCount) -> Self {
        value.0
    }
}

/// Cumulative weight assigned to a file or worker shard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ShardWeight(pub u64);

impl From<u64> for ShardWeight {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<ShardWeight> for u64 {
    #[inline]
    fn from(value: ShardWeight) -> Self {
        value.0
    }
}

/// Target maximum number of worker shards packed by
/// [`super::interface::RouteServicePort::pack_shards`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ShardBudget(pub usize);

impl From<usize> for ShardBudget {
    #[inline]
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<ShardBudget> for usize {
    #[inline]
    fn from(value: ShardBudget) -> Self {
        value.0
    }
}

/// One in-memory overlay file entry participating in path merging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OverlayEntry {
    /// Repository-relative overlay path.
    pub overlay_path: FilePath,
    /// File source text.
    pub source: SourceText,
    /// Effective executable permission bit.
    pub permission: ExecutablePermission,
}

/// Result of merging base inventory paths with given and beside overlays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MergedOverlay {
    /// Ordered effective file paths (base paths preserved in place, overlay-only appended).
    pub paths: Vec<FilePath>,
    /// Effective overlay entry winning at each overridden or appended path.
    pub effective: BTreeMap<FilePath, OverlayEntry>,
}

/// Weighted file descriptor scheduled into worker shards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RouteFile {
    /// Zero-based file ordinal in the call's effective file list.
    pub index: FileIndex,
    /// Observed or supplied byte length (0 when stat is missing).
    pub length: ByteLength,
    /// Number of distinct rule bindings enabled for this file.
    pub distinct_bindings: BindingCount,
}

/// One deterministic worker shard assigned by least-loaded bin packing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shard {
    /// File indices assigned to this shard in placement order.
    pub files: Vec<FileIndex>,
    /// Cumulative shard weight.
    pub total_weight: ShardWeight,
}

/// Closed vocabulary for route measurements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RoutePoint {
    /// Merge disk and supplied sources before assigning file identifiers.
    Merge,
    /// Assign selected files to executable scan shards.
    Plan,
}

impl From<RoutePoint> for PointName {
    fn from(value: RoutePoint) -> Self {
        match value {
            RoutePoint::Merge => {
                const { instrumentation::point_literal(super::constants::POINT_MERGE_OVERLAYS) }
            }
            RoutePoint::Plan => {
                const {
                    instrumentation::point_literal(
                        super::constants::POINT_BUILD_ROUTED_SHARDS_WITH_KEEPING,
                    )
                }
            }
        }
    }
}
