//! Reading a source with the language's own walk, for tests of relation items.
use super::decode::{self, Cell, DecodeContext};
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary};
use ryo_language::CatalogMembership;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellWord;
use ryo_language::Count;
use ryo_language::RelationsItem;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::{Fill, FillExtent};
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
    assert_eq!(result.answer, Fill::Written(FillExtent::Asked));
    assert_eq!(usize::from(result.columns), Item::TYPED_COLUMNS.len());
    assert!(!result.partial);
    let context = DecodeContext {
        symbols: None,
        lookup: Some(&result.lookup),
        bytes: source.as_bytes(),
        files: &[],
        shown,
        unknowns: &[],
    };
    let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(Item::RELATION);
    let mut rows = result
        .values
        .iter()
        .map(|row| {
            assert_eq!(row.len(), kinds.len());
            kinds
                .iter()
                .zip(row)
                .map(|(kind, word)| {
                    decode::decode_word(*kind, CellWord::from(*word), &context, QuietKit)
                })
                .collect()
        })
        .collect::<Vec<_>>();
    ordered(&mut rows, &result.order);
    rows
}

/// The fixture identifiers count mixed children in depth-first order.
pub(crate) fn ordered(rows: &mut [Vec<Cell>], order: &[u32]) {
    for cell in rows.iter_mut().flatten() {
        if let Cell::Node(id) = cell
            && *id < (1_u32 << 31_u32)
        {
            *id = order[usize::try_from(*id).expect("fixture position")];
        }
    }
    rows.sort();
}
