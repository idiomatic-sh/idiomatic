//! Fact column word predicate evaluation for direct and recorded witness passes.

use crate::screen::concepts::compile::types::{FactSlot, WitnessProgram};
use crate::screen::concepts::probe::types::PatternCheck;
use crate::screen::concepts::witness_run::types::{NeedMemoAnswer, WitnessEvalState};
use crate::screen::interface::ScreenFile;
use ryo_table::table::schema::ColumnNumber;

/// Search one column of the current file for a compiled pattern.
pub(crate) trait FactWordsServicePort: Send + Sync {
    /// Search one column, using distinct words cached from prior predicates when available.
    fn evaluate<F>(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        check: PatternCheck,
        file: &F,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer
    where
        F: ScreenFile;
}
