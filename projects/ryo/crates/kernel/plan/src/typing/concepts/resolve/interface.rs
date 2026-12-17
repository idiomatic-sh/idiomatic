//! Source resolution for select expressions.

use crate::lower::types::SchemaResolution;
use crate::typing::errors::TypingError;
use crate::typing::types::RelationLookupKey;
use crate::typing::types::SlotName;
use crate::typing::types::TypedStep;
use crate::typing::types::TypingState;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_syntax::types::QuerySource;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::StepIdentity;
use ryo_ryoql::query_tokens::types::StepName;

/// Resolve a select source to its typed schema.
pub trait ResolveServicePort {
    /// Look up a previously defined step by [`StepName`].
    ///
    /// # Errors
    /// Returns a refusal when the name is not bound to an earlier step.
    fn find_step<'s>(
        &self,
        state: &'s TypingState<'_>,
        name: &StepName,
    ) -> Result<&'s TypedStep, TypingError>;
    /// Resolve a relation name against catalog, named declarations, hosted tables, or observations.
    ///
    /// # Errors
    /// Returns a refusal when the requested relation is unavailable.
    fn resolve_relation_step(
        &self,
        state: &TypingState<'_>,
        name: RelationLookupKey<'_>,
        span: QuerySpan,
    ) -> Result<TypedStep, TypingError>;
    /// Resolve a relation-valued call argument into its [`TypedStep`].
    ///
    /// # Errors
    /// Returns a refusal when the argument does not identify a valid input.
    fn call_input(
        &self,
        state: &TypingState<'_>,
        call: &Call,
        slot: SlotName,
    ) -> Result<TypedStep, TypingError>;
    /// Extract a step's assigned [`StepIdentity`], if any.
    fn step_identity(&self, name: &StepName) -> SchemaResolution<StepIdentity>;

    /// Resolve a [`QuerySource`] into a [`TypedStep`].
    ///
    /// # Errors
    /// Returns a refusal when the source is not visible in this query.
    fn resolve_source(
        &self,
        state: &TypingState<'_>,
        source: &QuerySource,
    ) -> Result<TypedStep, TypingError>;
}
