//! Resolve a selected operator into its worker-specific recipe.
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectedRecipe;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Bind a typed operator through the collection chosen by the worker.
pub(crate) trait RecipeServicePort<Call> {
    /// Materialize the selected item's exact output with this worker's dictionary.
    fn bind_selected(
        &self,
        selection: SelectedRecipe,
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;

    /// Compile the recipe for an ordinary catalog call.
    fn bind_item(
        &self,
        call: &Call,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;
}
