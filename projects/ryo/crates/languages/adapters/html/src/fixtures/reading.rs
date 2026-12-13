//! Reading a source with the language's own walk, for tests of relation items.

use crate::fixtures::contracts::walk;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{
    AbsenceCause, CatalogMembership, Count, FactAnswer, FillItem, RelationsItem, SourcePath,
};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.html";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
#[must_use = "returns the FactAnswer produced by filling this relation item"]
pub(crate) fn reading<Item>(source: &'static str) -> FactAnswer
where
    Item: FillItem,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as RelationsItem>::relation();
    let instance = walk();
    let count = Count::from(<Item::Relation as RelationsItem>::columns().len());
    match FillProbe::new(&instance, crate::fixtures::contract::QuietKit).fill(
        SourcePath::from(SHOWN),
        SyntaxSource(source.as_bytes()),
        relation,
        all_columns(count),
    ) {
        Ok(FillSummary { answer, .. }) => answer,
        Err(_) => FactAnswer::Refused(AbsenceCause::NotYetRead),
    }
}
