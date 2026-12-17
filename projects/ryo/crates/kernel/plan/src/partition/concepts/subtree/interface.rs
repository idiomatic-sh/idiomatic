//! Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::subtree::types::ClassCheck;
use crate::partition::concepts::subtree::types::NodeKeys;
use ryo_operators::operator_catalog::types::SubtreeClassArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::CellKind;

/// Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.
pub trait SubtreeServicePort: Send + Sync {
    /// Verify all key columns of a `subtree-class` step carry `CellKind::Node`.
    fn subtree_class_has_node_keys(
        &self,
        steps: &Steps,
        subtree: &SubtreeClassArguments,
    ) -> NodeKeys;

    /// Verify a `subtree-class` step's class column is only compared within file-local selects and dropped before emit.
    fn is_local_class(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        origin: StepNumber,
    ) -> ClassCheck;
}
