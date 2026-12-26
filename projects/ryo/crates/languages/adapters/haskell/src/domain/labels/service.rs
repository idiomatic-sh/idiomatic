//! Publish Haskell field names in their exact `tree-sitter-haskell` field-id order.

use super::interface::LabelsServicePort;
use super::types::Field;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::{Instruments, NameText};
use strum::IntoEnumIterator as _;

/// Ordered field-name publisher for Haskell.
#[derive(Clone, Debug)]
pub(super) struct LabelsService<I> {
    /// Worker measurement instruments.
    instruments: I,
}

impl<I> LabelsService<I>
where
    I: Instruments,
{
    /// Bind worker instruments once per provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> LabelsServicePort for LabelsService<I>
where
    I: Instruments,
{
    fn names(&self) -> FieldNames {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(LabelsService.names)
            )
            .into(),
            || FieldNames(Field::iter().map(NameText::from).collect()),
        )
    }
}
