//! Shared column lookup, step indexing, and select expression resolution helpers.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::SubjectUse;
use ryo_operators::{RuleOrdinal, StepNumber};
use std::collections::BTreeSet;

/// Shared column lookup, step indexing, and select expression resolution helpers.
pub(crate) trait ColumnsServicePort: Send + Sync {
    /// Propagate final file-subject column backward to crossing inputs.
    fn compute_subject_scopes(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        cut: &BTreeSet<StepNumber>,
    ) -> Vec<SubjectUse>;
}
