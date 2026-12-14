//! What every item of the `relations` collection must pass: the rows owned by this provider.

/// Verifies the linked walk answers the relation declared by this item.
#[cfg(test)]
pub(crate) fn check<Item>()
where
    Item: ryo_language::FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as ryo_language::RelationsItem>::relation();
    let language = match crate::fixtures::contracts::linked() {
        Ok(linked) => linked,
        Err(error) => panic!("typescript language links cleanly for item check: {error}"),
    };
    assert_eq!(
        language.walk().coverage(relation),
        ryo_language::Coverage::Answers,
        "item relation {relation:?} must be answered by typescript walk",
    );
}
