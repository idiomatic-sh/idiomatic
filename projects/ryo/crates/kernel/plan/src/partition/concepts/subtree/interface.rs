//! Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::subtree::types::ClassCheck;
use ryo_operators::{RuleOrdinal, StepNumber};

/// Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.
pub(crate) trait SubtreeServicePort: Send + Sync {
    /// Verify a `subtree-class` step's class column is only compared within file-local selects and dropped before emit.
    fn is_local_class(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        origin: StepNumber,
    ) -> ClassCheck;
}
