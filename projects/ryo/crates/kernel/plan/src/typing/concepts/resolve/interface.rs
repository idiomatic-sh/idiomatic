//! Source resolution for select expressions.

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
    fn find_step<'s>(
        &self,
        state: &'s TypingState<'_>,
        name: &StepName,
    ) -> Result<&'s TypedStep, TypingError>;
    /// Resolve a relation name against catalog, named declarations, hosted tables, or observations.
    fn resolve_relation_step(
        &self,
        state: &TypingState<'_>,
        name: RelationLookupKey<'_>,
        span: QuerySpan,
    ) -> Result<TypedStep, TypingError>;
    /// Resolve a relation-valued call argument into its [`TypedStep`].
    fn call_input(
        &self,
        state: &TypingState<'_>,
        call: &Call,
        slot: SlotName,
    ) -> Result<TypedStep, TypingError>;
    /// Extract a step's assigned [`StepIdentity`], if any.
    fn step_identity(&self, name: &StepName) -> Result<StepIdentity, UnresolvedResolve>;

    /// Resolve a [`QuerySource`] into a [`TypedStep`].
    fn resolve_source(
        &self,
        state: &TypingState<'_>,
        source: &QuerySource,
    ) -> Result<TypedStep, TypingError>;
}

/// The requested resolve fact could not be established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnresolvedResolve;
