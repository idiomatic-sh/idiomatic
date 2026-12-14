//! Execute an already resolved rule against the current file.

use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use ryo_table::Tables;

/// Dispatch a single binding against the current file.
pub(crate) trait RuleDispatchServicePort<S: Tables> {
    /// Consume the binding's initial coverage and produce its local result.
    fn evaluate(self, partials: Vec<PartialRead>) -> RuleAnswer<S>;
}
