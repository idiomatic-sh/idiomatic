//! What every item of the `relations` collection must pass: the relation belongs to the catalog.

use ryo_language::{CatalogMembership, FillItem, RelationsItem};

/// The selected item must fully answer the requested columns of its sample.
pub(crate) fn check<Item>(answer: &ryo_language::FactAnswer)
where
    Item: FillItem,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    assert_eq!(
        answer,
        &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
        "{:?}: incomplete item fill",
        <Item::Relation as RelationsItem>::relation()
    );
}
