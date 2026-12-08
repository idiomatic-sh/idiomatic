//! Crate-private syntax kind check contract.

use crate::kind_check::types::KindVerdict;
use crate::lower::types::PlanRelation;
use ryo_operators::{Compare, OperatorCall};
use ryo_relations::{Catalog, KindVocabularies};

/// Checks every kind-column word asked by a rule's steps against linked language vocabularies.
pub(crate) trait KindCheck: Send + Sync {
    /// Return the first unknown syntax kind word in `steps`, if any.
    fn check(
        &self,
        steps: &[OperatorCall],
        relations: &[PlanRelation],
        vocabularies: &KindVocabularies,
        catalog: &impl Catalog,
        compare: &impl Compare,
    ) -> KindVerdict;
}
