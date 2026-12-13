//! Reading a source with the language's own walk, for tests of relation items.

use crate::domain::file_view::types::GoWalk;
use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, all_columns, fill_with};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    AbsenceCause, CatalogMembership, Count, FactAnswer, FillItem, RelationsItem, SourcePath,
};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.go";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the fact fill answer produced by walking the sample source"]
pub(crate) fn reading<Item>(source: &'static str) -> FactAnswer
where
    Item: FillItem<Walk = GoWalk<crate::fixtures::contract::QuietKit>>,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as RelationsItem>::relation();
    let walk = walk();
    let count = Count::from(<Item::Relation as RelationsItem>::columns().len());
    let filled = fill_with(
        &walk,
        SourcePath::from(SHOWN),
        SyntaxSource(source.as_bytes()),
        relation,
        all_columns(count),
    );
    assert!(filled.is_ok(), "reading sample failed: {filled:?}");
    match filled {
        Ok(FillSummary { answer, .. }) => answer,
        Err(_) => FactAnswer::Refused(AbsenceCause::NotYetRead),
    }
}
