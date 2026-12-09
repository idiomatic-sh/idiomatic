//! Internal expansion interface for lowering a pack into typed steps.

use crate::expansion::types::ExpandedPack;
use crate::lower::types::{DeclaredShape, PackPrograms};
use ryo_operators::{
    OperatorCall, OperatorFault, OperatorLookup, OperatorName, OperatorWord, StepInputs,
};
use ryo_relations::{
    FactForm, HostKind, HostedRelation, NameRef, Relation, RelationLookup, RowScope,
};
use ryo_ryoql::BoundObservationInput;
use ryo_table::{CellKind, Shape};

/// Catalog and operator metadata queries required during pack expansion.
pub(crate) trait ExpansionContext {
    /// Look up a built-in catalog relation by name.
    fn relation_named(&self, name: NameRef<'_>) -> RelationLookup;
    /// Build the admitted [`Shape`] for a built-in catalog relation.
    fn catalog_relation_shape(&self, relation: Relation) -> Shape;
    /// Return the row scope of a built-in catalog relation.
    fn relation_scope(&self, relation: Relation) -> RowScope;
    /// Return the fact form of a built-in catalog relation.
    fn relation_fact_form(&self, relation: Relation) -> FactForm;
    /// Convert a hosted column kind into its storage [`CellKind`].
    fn host_cell_kind(&self, kind: HostKind) -> CellKind;
    /// Return the canonical spelling of an operator name.
    fn operator_word(&self, name: OperatorName) -> OperatorWord<'static>;
    /// Resolve an authored operator word.
    fn find_operator(&self, word: OperatorWord<'_>) -> OperatorLookup;
    /// Return the input step ordinals referenced by an operator call.
    fn operator_inputs(&self, call: &OperatorCall) -> StepInputs;
    /// Admit an operator call's output shape from its input shapes.
    fn operator_shape(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<Shape, OperatorFault>;
}

/// Context shared across every rule lowered in one pack.
pub(crate) struct ExpandRequest<'a, E> {
    /// Pack of rules and parsed modules.
    pub pack: &'a PackPrograms,
    /// Built-in relation catalog and operator metadata context.
    pub context: &'a E,
    /// Hosted relations declared for the load or query.
    pub hosted: &'a [HostedRelation],
    /// Language-declared non-catalog relations.
    pub declared: &'a [DeclaredShape],
    /// Direct bound observation inputs (used by `judge` when checking a single query).
    pub bound_observations: &'a [BoundObservationInput],
}

/// Expands a pack into hash-consed steps and admitted shapes.
pub(crate) trait Expand: Send + Sync {
    /// Expand one pack into steps, relation declarations, planned rules, and unplanned rules.
    fn expand<E>(&self, request: ExpandRequest<'_, E>) -> ExpandedPack
    where
        E: ExpansionContext;
}
