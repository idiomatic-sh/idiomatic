//! Private inputs used while classifying a bound projection.
use crate::compare::types::Scalar;
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::Shape;
/// Compiler inputs borrowed only while proving which keys survive.
pub(crate) struct BoundProjectionFacts<'a> {
    /// Current execution graph.
    pub program: &'a PreparedProgram,
    /// Binding being analyzed.
    pub node: PlanNodeId,
    /// Schemas in source order.
    pub shapes: &'a [&'a Shape],
    /// Compiled predicate.
    pub condition: &'a Scalar,
    /// Projected expressions.
    pub values: &'a [Scalar],
}
