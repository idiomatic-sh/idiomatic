//! What every item of the `relations` collection must pass: the rows owned by this provider.

use crate::domain::file_view::types::GoWalk;
use ryo_language::{CatalogMembership, FillItem, RelationsItem};

/// Checks this provider's rows against one relation item.
pub(crate) fn check<Item>()
where
    Item: FillItem<Walk = GoWalk>,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let _relation = <Item::Relation as RelationsItem>::relation();
}
