//! Resolve pre-witness guards and select unresolved bindings.
use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
/// Decide which bindings still need a witness after partial and recovered reads.
pub trait ProbeServicePort: Send + Sync {
    /// Queue unresolved bindings and count known surviving bindings.
    fn resolve<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) -> Count
    where
        F: ScreenFile;
}
