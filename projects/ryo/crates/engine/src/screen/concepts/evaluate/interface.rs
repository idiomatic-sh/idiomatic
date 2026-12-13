//! Swappable checks-pass contract.

use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use ryo_plan::BindingNumber;

/// The checks pass, swappable through `ScreenService::new`.
/// Strategies can delegate to a `WitnessRunService` supplied by the composition root.
pub trait WitnessRun: Send + Sync {
    /// Evaluates witness programs after fact filling, keeping every `Skip` of `contents`.
    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile;
}
