//! Compare each relation encoder’s borrowed output directly in catalog column order.

/// Require the complete encoded row, including its exact width.
#[track_caller]
pub(crate) fn words(
    actual: &[ryo_table::table::types::CellWord],
    expected: &[ryo_table::table::types::CellWord],
) {
    assert_eq!(actual, expected, "relation cell sequence differs");
}
