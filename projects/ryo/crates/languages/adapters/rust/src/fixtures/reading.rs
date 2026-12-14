//! Reading a source with the language's own walk, for tests of relation items.

use super::decode::Cell;
use crate::fixtures::contracts::walk_with;
use crate::inbound::use_cases::walk::fixtures::{CountingKit, FillProbe, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{CatalogMembership, Count, RelationsItem, SourcePath};
use std::sync::atomic::Ordering;

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.rs";

/// Reads `source` with the language's own walk for `Item`'s relation, checking the answer and returning every cell.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the decoded rows from walking the sample source"]
pub(crate) fn reading<Item>(
    shown: &str,
    source: &'static str,
    point: &'static str,
) -> Vec<Vec<Cell>>
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let relation = <Item as RelationsItem>::relation();
    let worker = CountingKit {
        point: Some(ryo_language::PointName::from(point)),
        ..CountingKit::default()
    };
    let storage = CountingKit {
        point: worker.point,
        ..CountingKit::default()
    };
    let walk = walk_with(worker.clone());
    let count = Count::from(<Item as RelationsItem>::columns().len());
    let result = match FillProbe::new(&walk, storage.clone()).fill(
        SourcePath::from(shown),
        SyntaxSource(source.as_bytes()),
        relation,
        all_columns(count),
    ) {
        Ok(summary) => summary,
        Err(error) => panic!("reading sample failed: {error:?}"),
    };
    assert_eq!(worker.enters.load(Ordering::Relaxed), 1, "{point}");
    assert_eq!(worker.leaves.load(Ordering::Relaxed), 1, "{point}");
    assert_eq!(storage.enters.load(Ordering::Relaxed), 0, "{point}");
    assert_eq!(storage.leaves.load(Ordering::Relaxed), 0, "{point}");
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
