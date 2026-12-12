//! Unit assertions for items read through the Rust walk.

use crate::domain::file_view::interface::RustFill;
use ryo_language::{CatalogMembership, Count, FactAnswer, RelationsItem as _};

/// Checks that a typed item answered and wrote its columns and expected number of rows.
pub(crate) fn check<Item>(answer: &FactAnswer, columns: Count, rows: Count, expected_rows: Count)
where
    Item: RustFill,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    assert!(matches!(answer, FactAnswer::Answered(_)));
    assert_eq!(rows, expected_rows);
    assert_eq!(usize::from(columns), Item::Relation::columns().len());
}
