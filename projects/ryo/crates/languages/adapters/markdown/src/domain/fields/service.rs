//! Field-name vocabulary publication service for Markdown.

use super::interface::FieldsServicePort;
use super::types::Field;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::{Instruments, NameText};
use strum::IntoEnumIterator as _;

/// Publishes Markdown structural field names.
#[derive(Clone, Debug)]
pub(super) struct FieldsService<I> {
    /// Worker instrumentation kit.
    instruments: I,
}

impl<I: Instruments> FieldsService<I> {
    /// Bind worker instruments once.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FieldsServicePort for FieldsService<I> {
    fn names(&self) -> FieldNames {
        self.instruments.measure(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(FieldsService.names)
            )
            .into(),
            || {
                FieldNames(
                    Field::iter()
                        .map(|field| NameText::from(<&str>::from(field)))
                        .collect(),
                )
            },
        )
    }
}
