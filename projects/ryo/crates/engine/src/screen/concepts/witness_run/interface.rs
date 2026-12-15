//! Swappable checks-pass contract.

use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use ryo_plan::lower::types::BindingNumber;

/// The checks pass, selected by the caller in the screen inputs.
pub trait WitnessRunServicePort: Send + Sync {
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
