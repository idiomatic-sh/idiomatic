//! Resolve typed operator calls against a selected collection.
use super::types::SelectedRecipe;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use ryo_table::table::schema::Shape;

/// Closed collection shared by catalog lookup, logical binding and kernel preparation.
/// Clones supplied to a catalog and kernel must preserve configured behavior. Authored
/// operator names and observation identities remain those of the query vocabulary.
pub trait OperatorBindingsServicePort {
    /// Resolve the producers in authored order.
    fn sources(&self, call: &OperatorCall) -> StepInputs;
    /// Derive the result shape without entering a second observation window.
    ///
    /// # Errors
    /// Rejects incompatible source schemas or operator arguments.
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind a non-select operation to the prepared input schema.
    ///
    /// # Errors
    /// Returns the selected operator’s preparation fault.
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<SelectedRecipe, OperatorFault>;
}
