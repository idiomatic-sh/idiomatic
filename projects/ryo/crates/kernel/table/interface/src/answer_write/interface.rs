//! The `answer_write` contract.

use crate::table::types::AnswerLocation;
use crate::table::types::CellWord;
/// A packed answer writer takes ownership of each published row and its location.
pub trait AnswerWriteServicePort {
    /// The store's packed answer rows.
    type Table;
    /// Moves the box into Row.words and stores the location beside it. M1 specifies the boxed layout
    /// (mechanisms.md:229–232) and one write per kept row (mechanisms.md:238–241).
    fn answer(&mut self, words: Box<[CellWord]>, location: AnswerLocation);
    /// Publishes the packed rows with their locations.
    fn finish(self) -> Self::Table;
}
