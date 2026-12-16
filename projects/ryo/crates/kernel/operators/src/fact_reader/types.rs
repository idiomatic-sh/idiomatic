//! Named domain data and its conversions.
use crate::prepare::types::PreparedProgram;
use crate::steps::types::RelationInput;
use ryo_table::table::schema::Shape;

/// A provider relation and the declared shape of its lent tables.
#[derive(Clone, Copy, Debug)]
pub struct FactSource<'a> {
    /// Prepared graph holding declared provider demands.
    pub program: &'a PreparedProgram,
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a Shape,
}
