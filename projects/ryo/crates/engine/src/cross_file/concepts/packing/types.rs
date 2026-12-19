//! Borrowed source tables, published incrementally.
use ryo_table::table::schema::ColumnNumber;
/// One source table offered to a packing session.
#[derive(Debug)]
pub struct CarryBlock<'t, B, T> {
    /// Block identifier passed through to the consumer.
    pub block: B,
    /// Source table handle to pack.
    pub table: &'t T,
    /// Retained column ordinals; unmentioned columns collapse to NULL constants.
    pub retained: &'t [ColumnNumber],
}

/// One completed block in the transfer world's numbering.
#[derive(Debug)]
pub struct PackedBlock<B, P> {
    /// The source's identity, unchanged.
    pub block: B,
    /// The translated table.
    pub packed: P,
}
