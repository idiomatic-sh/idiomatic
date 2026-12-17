//! Syntax kind check contract.

use crate::expansion::types::PlanRelation;
use crate::kind_check::types::KindVerdict;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_relations::description::types::KindVocabularies;

/// Checks every kind-column word asked by a rule's steps against linked language vocabularies.
pub trait KindCheckServicePort: Send + Sync {
    /// Return the first unknown syntax kind word in `steps`, if any.
    fn check(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
    ) -> KindVerdict;
}
