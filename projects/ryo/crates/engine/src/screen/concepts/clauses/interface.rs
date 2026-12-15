//! Swappable contents-pass contract.

use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use ryo_plan::lower::types::BindingNumber;

/// The contents pass, selected by the caller in the screen inputs.
pub trait ClausesServicePort: Send + Sync {
    /// Screens each binding against tree kinds, fields, and words without reading any fact.
    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile;
}
