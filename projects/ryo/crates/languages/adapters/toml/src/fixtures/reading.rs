//! Reading a source with the language's own walk, for tests of relation items.

use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{CatalogMembership, Count, FactAnswer, FillItem, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.toml";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the fact fill answer produced by walking the sample source"]
pub(crate) fn reading<Item>(source: &'static str) -> FactAnswer
where
    Item: FillItem,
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
        Ok(FillSummary { answer, .. }) => answer,
        Err(error) => panic!("reading sample failed: {error:?}"),
    }
}
