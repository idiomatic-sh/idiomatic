//! Clear the per-file buffers through the instruments bound to the provider.

use super::constants::{NONEMPTY_TABLES, USED_TABLES};
use super::interface::ModelServicePort;
use super::types::TomlModel;
use crate::domain::key_slots::interface::KeySlotsServicePort;
use ryo_language::CountName;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::PointName;

/// Resets the model without releasing reusable capacity.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I, K> {
    /// Instruments selected when linking this provider.
    instruments: I,
    /// Retain the worker-selected key table operations.
    slots: K,
}

impl<I: Instruments, K> ModelService<I, K> {
    /// Bind the provider's instruments once for all files.
    #[must_use = "inject this service into the walk"]
    pub(super) const fn new(instruments: I, slots: K) -> Self {
        Self { instruments, slots }
    }
}

impl<I: Instruments, K: KeySlotsServicePort> ModelServicePort for ModelService<I, K> {
    fn clear(&self, model: &mut TomlModel) {
        let used = used_tables(model, CountName::from(USED_TABLES));
        if u64::from(used.value) == 0 {
            return;
        }
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModelService.clear)
        )));
        model.mappings.clear();
        model.entries.clear();
        model.elements.clear();
        self.slots.clear(&mut model.children);
        model.counts.clear();
        let remaining = used_tables(model, CountName::from(NONEMPTY_TABLES));
        self.instruments.leave(start, &[used, remaining]);
    }
}

/// Count occupied collections independently of their retained capacity.
fn used_tables(model: &TomlModel, name: CountName) -> MeasurementCount {
    let occupied = u64::from(!model.mappings.is_empty())
        + u64::from(!model.entries.is_empty())
        + u64::from(!model.elements.is_empty())
        + u64::from(!model.children.is_empty())
        + u64::from(!model.counts.is_empty());
    MeasurementCount {
        name,
        value: occupied.into(),
    }
}
