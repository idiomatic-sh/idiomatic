//! Attribute a unique kind comparison to its source.
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::QueryView;
/// Attribute a unique kind comparison to its source.
pub trait KindConditionsServicePort: Send + Sync {
    /// Lend the sole kind comparison's location, retaining its original source and trace.
    fn located(&self, program: &WrittenProgram, word: QueryView<'_>) -> Attribution;
}
