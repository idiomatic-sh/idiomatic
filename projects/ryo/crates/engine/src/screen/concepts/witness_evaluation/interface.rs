//! Bound steps of the witness run pass.

use crate::screen::concepts::compile::types::BindingWitnessPlan;
use crate::screen::concepts::witness_run::types::{CutBindingOutcome, UncutRootOutcome};
use crate::screen::types::{Screens, Verdict};
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
/// Bound steps of the witness run pass.
pub(crate) trait WitnessEvaluationServicePort {
    /// Evaluate cut binding.
    fn evaluate_cut_binding(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> CutBindingOutcome;
    /// Certify exact nodes.
    fn certify_exact_nodes(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> Presence;
    /// Evaluate uncut roots.
    fn evaluate_uncut_roots(
        &mut self,
        screens: &Screens,
        plan: &BindingWitnessPlan,
    ) -> UncutRootOutcome;
    /// Try certify exact.
    fn try_certify_exact(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> Presence;
    /// Run checks pass.
    fn run_checks_pass(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count;
    /// Reset checks scratch.
    fn reset_checks_scratch(&mut self, screens: &Screens);
}
