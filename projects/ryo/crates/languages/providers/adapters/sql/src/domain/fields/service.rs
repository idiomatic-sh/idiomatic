//! Field-name vocabulary publication service for SQL.

use super::interface::FieldsServicePort;
use super::types::Role;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::{Instruments, NameText};
use strum::IntoEnumIterator as _;

/// Publishes ordered SQL grammar field names under the worker's instruments.
#[derive(Clone, Debug)]
pub(super) struct FieldsService<I> {
    /// Worker instrumentation kit.
    instruments: I,
}

impl<I> FieldsService<I>
where
    I: Instruments,
{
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
                    Role::iter()
                        .map(|role| NameText::from(<&str>::from(role)))
                        .collect(),
                )
            },
        )
    }
}
