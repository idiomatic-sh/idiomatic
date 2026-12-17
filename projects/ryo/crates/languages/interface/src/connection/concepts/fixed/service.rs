//! Checked offset into the file dictionary.
use super::interface::FixedServicePort;
use crate::author::types::{FixedNames, FixedWord};
use instrumentation::{Instruments, PointName};
use ryo_symbols::lookup::types::TextId;

/// Resolve a language's fixed words.
pub(super) struct FixedService<I> {
    /// Recorder shared by this worker.
    instruments: I,
}

impl<I: Instruments> FixedService<I> {
    /// Select the recorder for fixed-word lookup.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FixedServicePort for FixedService<I> {
    fn fixed(&self, names: &FixedNames, word: FixedWord) -> TextId {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FixedService.fixed)
            )),
            || {
                let place = u32::from(word);
                assert!(
                    usize::try_from(place).is_ok_and(|index| index < names.0.len()),
                    "the handle {word:?} is past the {} fixed names the base words were made with",
                    names.0.len(),
                );
                TextId::from(place.saturating_add(1_u32))
            },
        )
    }
}
