//! Publish Python field names in their stable element-table order.
use super::interface::LabelsServicePort;
use super::types::Field;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use strum::IntoEnumIterator as _;

/// Worker-local vocabulary measurement.
#[derive(Clone, Debug)]
pub(super) struct LabelsService<I> {
    /// The registering worker's instruments.
    instruments: I,
}

impl<I: Instruments> LabelsService<I> {
    /// Bind the same kit used for syntax reads.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LabelsServicePort for LabelsService<I> {
    fn names(&self) -> FieldNames {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(OrderedFields.names)
            )
            .into(),
            || FieldNames(Field::iter().map(NameText::from).collect()),
        )
    }
}
