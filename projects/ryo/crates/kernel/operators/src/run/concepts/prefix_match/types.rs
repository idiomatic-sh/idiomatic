//! Candidate positions for a syntax pattern anchor.
use crate::prepare::concepts::prefix::types::AnchorPlan;
use crate::run::concepts::prefix::types::PrefixHitOffset;
use ryo_table::table::types::Count;

/// Source of candidate positions for the chosen [`AnchorPlan`].
#[derive(Clone, Copy)]
pub(crate) enum AnchorSource {
    /// Anchor is statically or dynamically proved empty (0 candidates).
    Empty,
    /// Pre-filtered hit slice in `scratch.hit_positions[start..end]` from a fused `SingleNode` seed.
    SeedSlice(PrefixHitOffset, PrefixHitOffset),
    /// Direct CSR `tree.ids_of_kind` scan over the anchor's resolved `KindBits`.
    KindCodes,
}

/// Rarest anchor plan chosen for the open file alongside its candidate count and source.
pub(crate) struct AnchorChoice<'a> {
    /// Selected anchor plan.
    pub(crate) plan: &'a AnchorPlan,
    /// Candidate count for the selected anchor.
    pub(crate) count: Count,
    /// Where to read anchor candidate positions from.
    pub(crate) source: AnchorSource,
}

/// Observed state of an optional fused `SingleNode` seed matcher for the active extent.
#[derive(Clone, Copy)]
pub(crate) enum SeedStatus {
    /// Seed unavailable, unevaluated, mismatched extent, or fell back.
    Unavailable,
    /// Seed ran cleanly on the matching extent and produced zero hits.
    Empty,
    /// Seed ran cleanly on the matching extent with hits in `hit_positions[start..end]`.
    Hits(PrefixHitOffset, PrefixHitOffset),
}
