//! The `node` service: maps ASDL fields to table field codes.

use super::interface::NodeServicePort;
use crate::domain::labels::types::Field;
use ryo_language::{FieldCode, Instruments};

/// Field-code mapper implementing `NodeServicePort`.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeService<I> {
    /// Worker measurement instruments.
    instruments: I,
}

impl<I: Instruments> NodeService<I> {
    /// Bind the worker kit once when linking the provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> NodeServicePort for NodeService<I> {
    fn field_code(&self, field: Field) -> FieldCode {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(NodeService.field_code)
            )
            .into(),
            || FieldCode::from(field),
        )
    }
}
