//! Reading a source with the language's own walk, for tests of relation items.

use crate::domain::file_view::interface::RustFill;
use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{CatalogMembership, Count, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.rs";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the answer and written dimensions.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the answer and row dimensions from walking the sample source"]
pub(crate) fn reading<Item>(source: &'static str) -> FillSummary
where
    Item: RustFill,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as RelationsItem>::relation();
    let walk = walk();
    let count = Count::from(<Item::Relation as RelationsItem>::columns().len());
    match FillProbe::new(&walk, crate::fixtures::contract::QuietKit).fill(
        SourcePath::from(SHOWN),
        SyntaxSource(source.as_bytes()),
        relation,
        all_columns(count),
    ) {
        Ok(summary) => summary,
        Err(error) => panic!("reading sample failed: {error:?}"),
    }
}
