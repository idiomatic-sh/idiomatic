//! Interface for deciding a rule's file/cross-file cut and file slice.

use crate::expansion::types::Steps;
use crate::partition::types::PartitionedRule;
use ryo_operators::prepare::types::RuleOrdinal;

/// Decides one rule's cut and file slice from the facts carried by [`Steps`].
pub trait PartitionServicePort: Send + Sync {
    /// Decides one rule's cut, slice, and step scopes.
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule;
}
