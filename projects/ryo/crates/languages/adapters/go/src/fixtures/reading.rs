//! Exercise the production walk and catalog dispatch for a Go relation.

use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, all_columns, fill_with};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{CatalogMembership, Count, RelationsItem, SourcePath};

/// Request all columns of a typed relation.
///
/// # Panics
///
/// Panics if the worker refuses a sample.
pub(crate) fn reading<R>(path: &str, source: &str) -> FillSummary
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let result = fill_with(
        &walk(),
        SourcePath::from(path),
        SyntaxSource(source.as_bytes()),
        R::relation(),
        all_columns(Count::from(R::columns().len())),
    );
    let Ok(summary) = result else {
        panic!("sample walk failed")
    };
    summary
}
