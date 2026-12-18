//! Contract for deriving deterministic cache keys for rule-pack load groups.

use crate::outbound::load::adapters::programs::types::PackVersion;
use crate::outbound::load::types::{LoadGroup, PackBuildIdentity, PackGroupKey};
use instrumentation::Instruments;

/// Derive the address a persisted group must match on both reads and writes.
pub(crate) trait PackKeyServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Hash the build identity and every input affecting compilation of this group.
    #[must_use = "use the computed key to address and verify the pack"]
    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &LoadGroup<'_>,
    ) -> PackGroupKey;
}
