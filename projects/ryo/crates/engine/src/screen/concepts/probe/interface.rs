//! Resolve pre-witness guards and select unresolved bindings.
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use instrumentation::Instruments;
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
/// Decide which bindings still need a witness after partial and recovered reads.
pub trait ProbeServicePort: Send + Sync {
    /// Instruments selected at construction.
    type Recorder: Instruments;
    /// Recorder lent to each file session.
    fn instruments(&self) -> &Self::Recorder;
    /// A single borrowed file and its exclusive worker buffers.
    type Session<'a, F>: From<(&'a Self, &'a F, &'a mut ScreenScratch)> + ProbeSessionServicePort
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

/// Runs the selected pass on a bound file.
pub trait ProbeSessionServicePort {
    /// Queue unresolved bindings and count known surviving bindings.
    fn resolve(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],

        verdicts: &mut [Verdict],
    ) -> Count;
}
