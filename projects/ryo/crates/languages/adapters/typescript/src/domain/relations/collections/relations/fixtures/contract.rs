//! What every item of the `relations` collection must pass: the rows owned by this provider.

/// Verifies the linked walk answers the relation declared by this item.
#[cfg(test)]
pub(crate) fn check<R>()
where
    R: ryo_language::RelationsItem,
    ryo_language::CatalogMembership: From<[R; 0]>,
{
    let relation = R::relation();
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
