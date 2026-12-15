//! Dispatch rules against the selected file and worker.

use crate::scan::types::EnabledRule;
use ryo_table::table::types::Count;

/// Dispatch one binding while the file worker is exclusively borrowed.
pub(crate) trait RuleDispatchServicePort {
    /// Resolve, screen and publish the outcome for this enabled rule.
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule);
}
