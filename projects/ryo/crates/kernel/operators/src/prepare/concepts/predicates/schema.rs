//! Data contracts for literal source predicates that the screen can evaluate before opening a file.
use crate::prepare::types::InputNumber;
use ryo_table::table::schema::ColumnNumber;

/// Where a copied column can be read before the operation is executed.
pub(crate) struct SourceColumn {
    /// Producer position within the consuming operation.
    pub input: InputNumber,
    /// Column ordinal in that producer's shape.
    pub column: ColumnNumber,
}

/// Remaining allowance for the bounded build-139 disjunction, shared by its branches.
pub(crate) struct GlobBudget {
    /// Number of further calls the screen can represent.
    pub calls: ryo_table::table::types::Count,
    /// Total remaining bytes including each literal's separator.
    pub bytes: ryo_table::table::types::Count,
}
