//! Publish cut rules into a file's queue.
use super::types::{CutCarry, QueuedFrontiers};
use crate::completeness::types::RulePartials;
use crate::file_visit::types::GroupKey;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{EnabledRule, ScanCounters};

/// Decide which frontiers must survive until the crossing tables are flushed.
pub trait OutcomesServicePort: Send + Sync {
    /// Keep one witness when an entire request is empty.
    fn witness_empty_request(&self, enabled: &EnabledRule, queued_frontiers: &mut QueuedFrontiers);
    /// Return the local partial reads after publishing the completed transfer.
    ///
    /// # Errors
    /// A failed carry is recorded in the queue and returned to the local rule.
    fn finish_cut_rule_frontier(
        &self,
        enabled: &EnabledRule,
        group: GroupKey,
        carry: CutCarry,
        partials: RulePartials,
        queued: &mut QueuedFrontiers,
        counters: &mut ScanCounters,
    ) -> Result<RulePartials, FileRefusal>;
}
