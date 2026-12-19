//! Storage types for column-buffered catalog fills.

use crate::connection::types::FactAnswer;
use instrumentation::CountAmount;

/// Result of completing one column-buffered relation fill.
#[derive(Debug, PartialEq, Eq)]
pub struct FillResult {
    /// Answer returned to the engine.
    pub answer: FactAnswer,
    /// Number of rows written into the sink.
    pub rows: CountAmount,
}
