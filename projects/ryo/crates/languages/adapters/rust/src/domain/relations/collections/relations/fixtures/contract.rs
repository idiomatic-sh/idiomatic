//! Unit assertions for items read through the Rust walk.

use ryo_language::{CatalogMembership, Count, FactAnswer, RelationsItem};

/// Checks that a typed item answered and wrote its columns and expected number of rows.
pub(crate) fn check<Item>(answer: &FactAnswer, columns: Count, rows: Count, expected_rows: Count)
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    assert!(matches!(answer, FactAnswer::Answered(_)));
    assert_eq!(rows, expected_rows);
    assert_eq!(usize::from(columns), Item::columns().len());
}
