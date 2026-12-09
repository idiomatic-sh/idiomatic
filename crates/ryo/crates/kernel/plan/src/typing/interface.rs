//! Internal typing interface run only by `Lower::judge`.

use crate::typing::types::{LocatedFault, TypedQuery};
use ryo_relations::{Catalog, Description, Terms};
use ryo_ryoql::CheckedQuery;

/// Runs typed validation over a [`CheckedQuery`] without building an execution plan.
pub(crate) trait Typing: Send + Sync {
    /// Validate column kinds, scopes, closed vocabularies, and literal regexes in `query`.
    fn check<C, D, T>(
        &self,
        query: &CheckedQuery,
        catalog: &C,
        description: &D,
        terms: &T,
    ) -> Result<TypedQuery, Box<LocatedFault>>
    where
        C: Catalog,
        D: Description,
        T: Terms;
}
