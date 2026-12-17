//! Reading a source with the language's own walk, for tests of relation items.
use super::decode::Cell;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary};
use ryo_language::CatalogMembership;
use ryo_language::CatalogServicePort as _;
use ryo_language::Count;
use ryo_language::RelationsItem;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::{FactAnswer, FillExtent};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.rs";

impl<W: WalkProviderServicePort, T: TreeRead> FillProbe<'_, W, T> {
    /// Walk one file through the bound worker and check its complete answer.
    pub(crate) fn read<Item>(self, shown: &str, source: &str) -> Vec<Vec<Cell>>
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        let count = Count::from(Item::TYPED_COLUMNS.len());
        let result = self
            .fill(
                SourcePath::from(shown),
                ByteSlice::from(source.as_bytes()),
                Item::RELATION,
                fixtures::all_columns(count),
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
    assert_eq!(result.answer, FactAnswer::Answered(FillExtent::Asked));
    assert_eq!(usize::from(result.columns), Item::TYPED_COLUMNS.len());
    for column in &result.sink.columns {
        assert_eq!(column.len(), usize::from(result.rows));
    }
    super::contract::decode_columns(
        &result.sink,
        ryo_provider_fixtures::catalog(QuietKit).kinds(Item::RELATION),
        &result.lookup,
        source.as_bytes(),
        shown,
        &[],
    )
}
