//! Production measurements for this domain service.

/// Merge disk and supplied sources before assigning file identifiers.
pub(super) const POINT_MERGE_OVERLAYS: &[u8] = b"query.merge_overlays";

/// Assign selected files to executable scan shards.
pub(super) const POINT_BUILD_ROUTED_SHARDS_WITH_KEEPING: &[u8] =
    b"query.build_routed_shards_with_keeping";
