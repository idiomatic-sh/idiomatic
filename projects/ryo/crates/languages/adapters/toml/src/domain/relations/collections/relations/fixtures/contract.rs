//! Checks the complete answer returned by a provider item fill.

use ryo_language::{CatalogMembership, RelationsItem};

/// The selected item must fully answer the requested columns of its sample.
pub(crate) fn check<Item>(answer: &ryo_language::FactAnswer)
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    assert_eq!(
        answer,
        &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
        "{:?}: incomplete item fill",
        Item::relation()
    );
}
