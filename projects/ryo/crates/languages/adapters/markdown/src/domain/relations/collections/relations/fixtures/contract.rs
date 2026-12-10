//! What every item of the `relations` collection must pass: the relation belongs to the catalog.

use ryo_language::{CatalogMembership, FillItem, RelationsItem};

/// Checks that one `FillItem` targets a valid catalog relation.
pub(crate) fn check<Item>()
where
    Item: FillItem,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let _relation = <Item::Relation as RelationsItem>::relation();
}
