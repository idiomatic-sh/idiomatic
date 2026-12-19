//! Contract for deriving deterministic canonical cache keys for rule-pack load groups.

use crate::domain::pack_cache::types::{
    CanonicalKeyBytes, PackBuildIdentity, PackGroup, PackVersion,
};
use instrumentation::Instruments;

/// Derive the canonical byte address a persisted group must match on both reads and writes.
pub(crate) trait PackKeyServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Serialize the build identity and every input affecting compilation of this group into canonical key bytes.
    #[must_use = "hash the computed key bytes to address and verify the pack"]
    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &PackGroup<'_>,
    ) -> CanonicalKeyBytes;
}
