//! Internal typing interface run only by `Lower::judge`.

use crate::typing::types::{LocatedFault, TypedQuery, TypedStep};
use ryo_relations::{HostKind, NameRef, WordBlock};
use ryo_ryoql::CheckedQuery;
use ryo_table::{CellKind, NameText};

/// Catalog, description, and closed-vocabulary lookups needed while typing a query.
pub(crate) trait TypingContext {
    /// Resolve a built-in catalog relation into its typed step columns, scope, and edge kind.
    fn catalog_step(&self, name: NameRef<'_>) -> Option<TypedStep>;
    /// Convert a hosted column kind into its storage [`CellKind`].
    fn host_cell_kind(&self, kind: HostKind) -> CellKind;
    /// Return the closed word spellings admitted for `block`.
    fn term_words(&self, block: WordBlock) -> Vec<NameText<'static>>;
    /// Return the human-readable owner name of `block`.
    fn term_owner(&self, block: WordBlock) -> NameText<'static>;
}

/// Runs typed validation over a [`CheckedQuery`] without building an execution plan.
pub(crate) trait Typing: Send + Sync {
    /// Validate column kinds, scopes, closed vocabularies, and literal regexes in `query`.
    fn check<E>(&self, query: &CheckedQuery, context: &E) -> Result<TypedQuery, Box<LocatedFault>>
    where
        E: TypingContext;
}
