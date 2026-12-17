//! Swappable contents-pass contract.

use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use instrumentation::Instruments;
use ryo_plan::lower::types::BindingNumber;

/// The contents pass, selected by the caller in the screen inputs.
pub trait ClausesServicePort: Send + Sync {
    /// Instruments selected at construction.
    type Recorder: Instruments;
    /// Recorder lent to each file session.
    fn instruments(&self) -> &Self::Recorder;
    /// A single borrowed file and its exclusive worker buffers.
    type Session<'a, F>: From<(&'a Self, &'a F, &'a mut ScreenScratch)> + ClausesSessionServicePort
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

/// Runs the selected pass on a bound file.
pub trait ClausesSessionServicePort {
    /// Screens each binding against tree kinds, fields, and words without reading any fact.
    fn contents(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]);
}
