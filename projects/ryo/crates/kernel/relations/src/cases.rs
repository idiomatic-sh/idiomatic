//! Compare each relation encoder’s borrowed output directly in catalog column order.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::{CatalogServicePort as _, RelationsItem};
use crate::catalog::types::CatalogMembership;
use crate::cells::interface::CellsServicePort as _;
use instrumentation::Off;
use ryo_table::table::types::CellWord;

/// Exercise the production encoder selected for this exact registered declaration.
pub(crate) fn encode<D>(row: <D::Item as RelationsItem>::Row) -> <D::Item as RelationsItem>::Words
where
    D: RelationDeclaration,
    CatalogMembership: From<[D::Item; 0]>,
{
    crate::factory::new(Off).cells().encode_row::<D::Item>(row)
}

/// Require the complete encoded row, including its exact width.
#[track_caller]
pub(crate) fn words(actual: &[CellWord], expected: &[CellWord]) {
    assert_eq!(actual, expected, "relation cell sequence differs");
}
