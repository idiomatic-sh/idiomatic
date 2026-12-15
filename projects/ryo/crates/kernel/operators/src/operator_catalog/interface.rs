//! Metadata shared by the query reader and logical planner.
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::{OperatorCall, OperatorLookup, OperatorWord};

use ryo_table::table::schema::Shape;
/// Resolve query syntax and derive the output of a typed call from its ordered input shapes.
pub trait OperatorCatalogServicePort {
    /// Return names accepted in source order by the query vocabulary.
    fn operators(&self) -> &'static [OperatorName];
    /// Derive a typed output without executing the call.
    ///
    /// # Errors
    /// Returns the operator fault when an input schema, column or argument cannot supply the requested output.
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Resolve a written word including the join spelling.
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;
    /// Read the typed kernel identity after lowering.
    fn name(&self, call: &OperatorCall) -> OperatorName;
    /// Borrow the stable query-language spelling.
    fn word(&self, name: OperatorName) -> OperatorWord<'static>;
    /// Enumerate producer references in their semantic order.
    fn inputs(&self, call: &OperatorCall) -> StepInputs;
}
