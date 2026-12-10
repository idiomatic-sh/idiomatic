//! What every item of the `relations` collection must pass: the rows owned by this provider.

use crate::domain::file_view::interface::RustFill;
use ryo_language::{CatalogMembership, RelationsItem};

/// Checks this provider's rows against one relation item.
pub(crate) fn check<Item>()
where
    Item: RustFill,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let _relation = <Item::Relation as RelationsItem>::relation();
}
