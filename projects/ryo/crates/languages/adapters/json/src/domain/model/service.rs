//! Clear the per-file buffers through the instruments bound to the provider.

use super::constants::{HAD_LINES, HAD_PLACES, REMAINING_LINES, REMAINING_PLACES};
use super::interface::ModelServicePort;
use super::types::JsonModel;
use ryo_language::CountName;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::PointName;

/// Resets the model without releasing reusable capacity.
#[derive(Debug)]
pub(super) struct ModelService<I> {
    /// Instruments selected when linking this provider.
    instruments: I,
}

impl<I: Instruments> ModelService<I> {
    /// Bind the provider's instruments once for all files.
    #[must_use = "inject this service into the walk"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ModelServicePort for ModelService<I> {
    fn clear(&self, model: &mut JsonModel) {
        let had_places = !model.places.is_empty();
        let had_lines = !model.line_starts.is_empty();
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModelService.clear)
        )));
        model.places.clear();
        model.line_starts.clear();
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(HAD_PLACES),
                    value: u64::from(had_places).into(),
                },
                MeasurementCount {
                    name: CountName::from(HAD_LINES),
                    value: u64::from(had_lines).into(),
                },
                MeasurementCount {
                    name: CountName::from(REMAINING_PLACES),
                    value: u64::try_from(model.places.len()).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: CountName::from(REMAINING_LINES),
                    value: u64::try_from(model.line_starts.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
    }
}
