//! Crate-private syntax kind check contract.

use crate::kind_check::types::KindVerdict;
use crate::lower::types::PlanRelation;
use ryo_operators::{BoundComparison, Function, OperatorCall, OperatorFault};
use ryo_relations::{KindVocabularies, Relation, TreeReading};
use ryo_symbols::TextBytes;

/// Catalog and comparison lookup needed while validating syntax kind words.
pub(crate) trait KindCheckContext {
    /// Return the tree reading of a built-in catalog relation.
    fn tree_reading(&self, relation: Relation) -> TreeReading;

    /// Bind a scalar pattern comparison against a literal kind word.
    fn bind_comparison(
        &self,
        function: Function,
        pattern: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
}

/// Checks every kind-column word asked by a rule's steps against linked language vocabularies.
pub(crate) trait KindCheck: Send + Sync {
    /// Return the first unknown syntax kind word in `steps`, if any.
    fn check(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
        context: &impl KindCheckContext,
    ) -> KindVerdict;
}
