//! Maps Haskell `Field` variants to stable `FieldCode`s.

use super::interface::NodeServicePort;
use crate::domain::labels::types::Field;
use ryo_language::{FieldCode, Instruments};

/// Field-code encoder implementing `NodeServicePort`.
#[derive(Clone, Copy, Debug)]
pub(super) struct NodeService<I> {
    /// Worker measurement instruments.
    instruments: I,
}

impl<I> NodeService<I>
where
    I: Instruments,
{
    /// Bind worker instruments once per provider.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> NodeServicePort for NodeService<I>
where
    I: Instruments,
{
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
