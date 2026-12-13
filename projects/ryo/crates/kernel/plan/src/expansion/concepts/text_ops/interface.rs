//! Build span, text and tree operator calls.

use crate::expansion::concepts::state::types::GivenArgs;
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, OperatorName};

/// Build span, text and tree operator calls.
pub trait TextOpsServicePort: Send + Sync {
    /// Build span, regex, capture, render, prefixes, or subtree-class operator calls.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn build_text_and_tree_call(
        &self,
        given: &mut GivenArgs<'_>,
        op_name: OperatorName,
    ) -> Result<OperatorCall, PlanLoweringError>;
}
