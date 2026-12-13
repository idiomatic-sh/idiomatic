//! Attribute a unique kind comparison to its source.
use crate::{Attribution, QueryView, WrittenProgram};
/// Attribute a unique kind comparison to its source.
pub trait Conditions: Send + Sync {
    /// Lend the sole kind comparison's location, retaining its original source and trace.
    fn located(&self, program: &WrittenProgram, word: QueryView<'_>) -> Attribution;
}
