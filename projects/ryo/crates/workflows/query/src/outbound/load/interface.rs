//! What the `load` port asks when lowering missing compatible rule/schema groups.

use super::types::LoadGroups;
use ryo_programs::LoadedRules;

/// Lowers missing compatible rule/schema groups in first-occurrence order.
pub trait LoadOutboundPort: Send + Sync {
    /// Lowers each group in `groups` once and returns its [`LoadedRules`] in matching order.
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules>;
}
