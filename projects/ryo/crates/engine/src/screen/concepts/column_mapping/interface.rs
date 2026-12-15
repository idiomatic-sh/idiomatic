//! Physical ordinals and field identities for exact queries.
use crate::screen::concepts::exact::types::ExactField;
use ryo_table::table::{schema::ColumnNumber, types::CellKind};
/// Map projected column numbers to tree columns.
pub(crate) trait ColumnMappingServicePort: ClassifyFieldServicePort {
    /// Maps a projected tree column ordinal to its physical native column ordinal.
    #[must_use = "Use the physical column ordinal to check native tree column identity."]
    fn physical_column(
        &self,
        columns: &[ColumnNumber],
        column: ColumnNumber,
    ) -> Option<ColumnNumber>;
}

/// Classify a table column for exact projection.
pub(crate) trait ClassifyFieldServicePort {
    /// Maps a table `CellKind` to its [`ExactField`] when unambiguous.
    #[must_use = "Inspect the ExactField to classify an output column for exact certification."]
    fn field_from_kind(&self, kind: CellKind) -> ExactField;
}
