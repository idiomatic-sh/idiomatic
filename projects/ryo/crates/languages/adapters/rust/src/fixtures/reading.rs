//! Reading a source with the language's own walk, for tests of relation items.

use super::decode::Cell;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{CatalogMembership, Count, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.rs";

impl<W: WalkProviderServicePort<Instruments = I>, I: ryo_language::Instruments>
    FillProbe<'_, W, I>
{
    /// Walk one file through the bound worker and check its complete answer.
    pub(crate) fn read<Item>(self, shown: &str, source: &str) -> Vec<Vec<Cell>>
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        let count = Count::from(Item::columns().len());
        let result = self
            .fill(
                SourcePath::from(shown),
                SyntaxSource(source.as_bytes()),
                Item::relation(),
                all_columns(count),
            )
            .expect("relation fixture walk");
        reading::<Item>(&result, shown, source)
    }
}

/// Check the answer and decode all of its cells against the file.
pub(crate) fn reading<Item>(result: &FillSummary, shown: &str, source: &str) -> Vec<Vec<Cell>>
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    assert_eq!(
        result.answer,
        ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked)
    );
    assert_eq!(usize::from(result.columns), Item::columns().len());
    for column in &result.sink.columns {
        assert_eq!(column.len(), usize::from(result.rows));
    }
    super::contract::decode_columns(
        &result.sink,
        Item::kinds(),
        &result.lookup,
        source.as_bytes(),
        shown,
        &[],
    )
}
