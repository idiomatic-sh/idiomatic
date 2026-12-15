//! Resolve a witness requirement against a file.

use crate::screen::concepts::compile::types::{NeedId, WitnessProgram};
use crate::screen::concepts::witness_run::types::{NeedMemoAnswer, WitnessEvalState};
use crate::screen::interface::ScreenFile;

/// Resolve a witness requirement against a file.
pub(crate) trait EvaluateNeed {
    /// Evaluates one `ScreenNeed` with per-file memoization and short-circuiting.
    #[must_use = "Inspect NeedMemoAnswer to decide whether a witness root is proved empty."]
    fn eval_need<F>(
        &self,
        program: &WitnessProgram,
        id: NeedId,
        file: &F,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer
    where
        F: ScreenFile;
}
