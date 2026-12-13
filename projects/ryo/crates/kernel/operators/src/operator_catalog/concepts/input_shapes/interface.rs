//! Read primary and paired schemas in authored input order.
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;

/// Read primary and paired schemas in authored input order.
pub(crate) trait InputShapes<'a> {
    /// Read the primary input without manufacturing a schema for an unbound call.
    fn primary(&self) -> Result<&'a Shape, OperatorFault>;
    /// Resolve the requested output from exactly the specified side.
    fn sided(&self, output: &[OutputColumn]) -> Result<Shape, OperatorFault>;
}
