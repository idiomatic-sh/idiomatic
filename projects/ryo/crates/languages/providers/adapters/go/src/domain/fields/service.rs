//! Publish the ordered `tree-sitter-go` field roles.

use super::interface::FieldsServicePort;
use super::types::Role;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::{Instruments, NameText, PointName};
use strum::IntoEnumIterator as _;

/// Ordered Go field vocabulary service.
#[derive(Clone, Debug)]
pub(super) struct FieldsService<I> {
    /// Worker recorder.
    instruments: I,
}

impl<I: Instruments> FieldsService<I> {
    /// Bind the worker's measuring kit once.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FieldsServicePort for FieldsService<I> {
    fn names(&self) -> FieldNames {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FieldsService.names)
        )));
        let names = FieldNames(
            Role::iter()
                .map(|field| NameText::from(<&'static str>::from(field)))
                .collect(),
        );
        self.instruments.leave(start, &[]);
        names
    }
}
