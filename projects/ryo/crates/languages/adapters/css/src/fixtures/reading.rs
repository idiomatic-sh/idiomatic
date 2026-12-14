//! Reading a source with the language's own walk, for tests of relation items.

use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, all_columns, fill_with};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{CatalogMembership, Count, FactAnswer, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.css";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the fact fill answer produced by walking the sample source"]
pub(crate) fn reading<Item>(source: &'static str) -> FactAnswer
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    read_at::<Item>(SHOWN, source.as_bytes()).answer
}

/// Keep the columns and dictionary alongside the production answer for a typed reference.
pub(crate) fn read_at<Item>(shown: &str, source: &[u8]) -> FillSummary
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let relation = Item::relation();
    let css_walk = walk();
    let count = Count::from(Item::columns().len());
    match fill_with(
        &css_walk,
        SourcePath::from(shown),
        SyntaxSource(source),
        relation,
        all_columns(count),
    ) {
        Ok(summary) => summary,
        Err(error) => panic!("reading sample failed: {error:?}"),
    }
}
