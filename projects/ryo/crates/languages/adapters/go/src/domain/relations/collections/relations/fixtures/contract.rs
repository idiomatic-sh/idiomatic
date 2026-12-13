//! Checks the complete answer returned by a provider item fill.

use crate::domain::file_view::types::GoWalk;
use ryo_language::{CatalogMembership, FillItem, RelationsItem};

/// The selected item must fully answer the requested columns of its sample.
pub(crate) fn check<Item>(answer: &ryo_language::FactAnswer)
where
    Item: FillItem<Walk = GoWalk<crate::fixtures::contract::QuietKit>>,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    assert_eq!(
        answer,
        &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
        "{:?}: incomplete item fill",
        <Item::Relation as RelationsItem>::relation()
    );
}
