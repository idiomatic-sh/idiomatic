//! Compare the exact storage cells of a relation.
use ryo_table::table::types::CellWord;

/// Require the complete encoded row, including its exact width.
#[track_caller]
pub(crate) fn words(actual: &[CellWord], expected: &[CellWord]) {
    assert_eq!(actual, expected, "relation cell sequence differs");
}
