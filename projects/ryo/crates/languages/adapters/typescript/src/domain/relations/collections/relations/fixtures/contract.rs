//! What every item of the `relations` collection must pass: the rows owned by this provider.

/// Checks this provider's rows against one item.
#[cfg(test)]
pub(crate) fn check<Item>()
where
    Item: ryo_language::FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    crate::fixtures::contract::check_item::<Item>();
}
