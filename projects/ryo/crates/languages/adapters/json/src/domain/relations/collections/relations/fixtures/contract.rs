//! What every item of the `relations` collection must pass.

use ryo_language::{CatalogMembership, FillItem, RelationsItem};

/// Verifies that `Item` implements `FillItem` for a valid catalog relation.
pub(crate) fn check<Item>()
where
    Item: FillItem,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let _relation = <Item::Relation as RelationsItem>::relation();
}
