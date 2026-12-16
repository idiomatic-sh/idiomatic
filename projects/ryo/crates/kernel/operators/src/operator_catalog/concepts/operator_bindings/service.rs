//! Resolve each authored operation through its typed collection item.
use super::interface::OperatorBindingsServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;

/// Bind the selected item directly for each typed catalog operation.
macro_rules! bindings {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn sources(call: &OperatorCall) -> StepInputs {
            match call { $(OperatorCall::$variant(arguments) => operators::$module::factory::new(arguments).inputs(),)+ }
        }
        fn shape_of(call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape,OperatorFault> {
            match call { $(OperatorCall::$variant(arguments) => operators::$module::factory::new(arguments).shape(inputs),)+ }
        }
        fn bind_item(call: &OperatorCall, inputs: &[&Shape])
            -> Result<SelectedRecipe, OperatorFault> {
            match call {
                $(OperatorCall::$variant(arguments) => {
                    let item = operators::$module::factory::new(arguments);
                    item.prepare(inputs)
                },)+
            }
        }
    }
}

crate::operator_catalog::schema::collection!(bindings);

/// The worker's built-in dispatch and leaf observer.
#[derive(Clone)]
pub(super) struct OperatorBindingsService<I> {
    /// Observer selected with this collection.
    kit: I,
}
impl<I: Instruments> OperatorBindingsService<I> {
    /// Keep the same recorder across every catalog and preparation request.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> OperatorBindingsServicePort for OperatorBindingsService<I> {
    fn sources(&self, call: &OperatorCall) -> StepInputs {
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::sources)).into(),
            || sources(call),
        )
    }
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::shape_of)).into(),
            || shape_of(call, inputs),
        )
    }
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<SelectedRecipe, OperatorFault> {
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::bind_item)).into(),
            || bind_item(call, inputs),
        )
    }
}
