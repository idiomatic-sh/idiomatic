//! Publish Python field names in their stable element-table order.

use super::interface::LabelsServicePort;
use super::types::Field;
use strum::IntoEnumIterator as _;

/// Worker-local vocabulary measurement.
#[derive(Clone, Debug)]
pub(super) struct LabelsService<I> {
    /// The registering worker's instruments.
    instruments: I,
}

impl<I: ryo_language::Instruments> LabelsService<I> {
    /// Bind the same kit used for syntax reads.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> LabelsServicePort for LabelsService<I> {
    fn names(&self) -> ryo_language::FieldNames {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(OrderedFields.names)
            )
            .into(),
            || ryo_language::FieldNames(Field::iter().map(ryo_language::NameText::from).collect()),
        )
    }
}
