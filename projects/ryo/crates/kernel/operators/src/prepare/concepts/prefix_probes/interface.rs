//! Compile sibling predicates for probed syntax joins.
use super::schema::SiblingSide;
use crate::compare::types::Scalar;
use crate::prepare::concepts::prefix::types::ExistentialCheck;

/// Lower cross-source comparisons to a structural sibling check.
pub(crate) trait PrefixProbesServicePort {
    /// Reject comparisons that allow a child to witness its own existence.
    fn bind_sibling(
        &self,
        kept: SiblingSide<'_>,
        probed: SiblingSide<'_>,
        cross: &[&Scalar],
    ) -> Option<ExistentialCheck>;
}
