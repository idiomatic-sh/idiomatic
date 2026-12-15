//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.
use super::types::{PackExpander, StepBinding, StepLookup};
use crate::expansion::concepts::state::types::ProgramScope;
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::StepHash;
use crate::lower::types::PackRule;
use crate::lower::types::PlanLoweringError;
use crate::partition::types::BaseUse;
use ryo_operators::{OperatorCall, StepInputs, StepNumber};
use ryo_ryoql::{ImportDeclaration, WrittenProgram};
use ryo_table::table::schema::Shape;

/// Scope helpers, view extractors, and hash-consed step appending for pack expansion.
pub(crate) trait StateServicePort: Send + Sync {
    /// Build an import alias -> module id map from a document's imports.
    fn import_scope<'p>(&self, imports: &'p [ImportDeclaration]) -> ProgramScope<'p>;
    /// Look up a local step name in `scope`.
    fn lookup_step(
        &self,
        scope: &ProgramScope<'_>,
        name: StepBinding<'_>,
    ) -> Result<StepNumber, PlanLoweringError>;
    /// Reuse an admitted call or retain its hash for insertion after admission.
    fn inspect_step(&self, expander: &PackExpander<'_>, call: &OperatorCall) -> StepLookup;
    /// Record an already-admitted step into `expander` and its hash-cons table.
    fn record_admitted_step(
        &self,
        expander: &mut PackExpander<'_>,
        hash: StepHash,
        call: OperatorCall,
        step_inputs: StepInputs,
        admitted_shape: Shape,
        base_use: Option<BaseUse>,
    ) -> StepNumber;
    /// Bind a rule's imports and declared parameter values into a fresh [`ProgramScope`].
    fn prepare_rule_scope<'p>(
        &self,
        rule: &PackRule,
        program: &'p WrittenProgram,
    ) -> Result<ProgramScope<'p>, ExpandedFailure>;
}
