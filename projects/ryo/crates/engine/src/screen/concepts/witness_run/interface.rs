//! Swappable checks-pass contract.

use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use instrumentation::Instruments;
use ryo_plan::lower::types::BindingNumber;

/// The checks pass, selected by the caller in the screen inputs.
pub trait WitnessRunServicePort: Send + Sync {
    /// Instruments selected at construction.
    type Recorder: Instruments;
    /// Recorder lent to each file session.
    fn instruments(&self) -> &Self::Recorder;
    /// A single borrowed file and its exclusive worker buffers.
    type Session<'a, F>: From<(&'a Self, &'a F, &'a mut ScreenScratch)>
        + WitnessRunSessionServicePort
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

/// Runs the selected pass on a bound file.
pub trait WitnessRunSessionServicePort {
    /// Evaluates witness programs after fact filling, keeping every `Skip` of `contents`.
    fn checks(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]);
}
