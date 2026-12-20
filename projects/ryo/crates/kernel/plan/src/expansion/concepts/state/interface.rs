//! Scope helpers, view extractors, and hash-consed step appending for pack expansion.
use super::types::ExpansionBaseUses;
use super::types::StepRemap;
use super::types::{PackExpander, StepBinding, StepLookup};
use crate::expansion::concepts::state::types::ProgramScope;
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::SharedSteps;
use crate::expansion::types::StepHash;
use crate::lower::errors::PlanLoweringError;
use crate::lower::types::PackRule;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::program::types::ImportDeclaration;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_table::table::schema::Shape;

/// Scope helpers, view extractors, and hash-consed step appending for pack expansion.
pub trait StateServicePort: Send + Sync {
    /// Remap every input [`StepNumber`] inside an [`OperatorCall`].
    ///
    /// # Panics
    /// Panics if a compact or rebuilt mapping omits a referenced input.
    fn remap_call(&self, call: &OperatorCall, mapping: StepRemap<'_>) -> OperatorCall;

    /// Hash-cons `call` into `shared`, returning its dense [`StepNumber`].
    fn intern_shared(&self, shared: &mut SharedSteps, call: OperatorCall) -> StepNumber;

    /// Intern one call into [`SharedSteps`] after remapping its input step ordinals.
    /// The mapping is indexed by the original step number and contains compacted ordinals.
    ///
    /// # Panics
    /// Panics if the mapping omits a referenced input.
    fn append_shared(
        &self,
        shared: &mut SharedSteps,
        call: &OperatorCall,
        mapping: &[StepNumber],
    ) -> StepNumber;

    /// Build an import alias -> module id map from a document's imports.
    fn import_scope<'p>(&self, imports: &'p [ImportDeclaration]) -> ProgramScope<'p>;
    /// Look up a local step name in `scope`.
    ///
    /// # Errors
    /// Returns a refusal when no step has the requested name.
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
        bases: ExpansionBaseUses,
    ) -> StepNumber;
    /// Bind a rule's imports and declared parameter values into a fresh [`ProgramScope`].
    ///
    /// # Errors
    /// Returns a refusal when the rule cannot bind its declared inputs.
    fn prepare_rule_scope<'p>(
        &self,
        rule: &PackRule,
        program: &'p WrittenProgram,
    ) -> Result<ProgramScope<'p>, ExpandedFailure>;
}
