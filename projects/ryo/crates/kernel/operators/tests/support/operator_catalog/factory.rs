//! Build named graph inputs and substitute catalog bindings for public worker tests.
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use ryo_operators::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// A single named node column for one side of a set operation.
pub(crate) fn node_shape(name: &str) -> Shape {
    Shape::from(vec![ShapeColumn {
        name: name.to_owned().into(),
        kind: CellKind::Node,
    }])
}

/// Graph nodes in their declared column order.
pub(crate) fn node_columns(names: &[&str]) -> Shape {
    names
        .iter()
        .map(|name| ShapeColumn {
            name: (*name).to_owned().into(),
            kind: CellKind::Node,
        })
        .collect::<Vec<_>>()
        .into()
}

/// Deliberately different public bindings to detect an internal catalog fallback.
#[derive(Clone)]
pub(crate) struct ReplacementOperators<B>(pub(crate) Option<OperatorCall>, pub(crate) B);

impl<B: OperatorBindingsServicePort> OperatorBindingsServicePort for ReplacementOperators<B> {
    fn sources(&self, call: &OperatorCall) -> StepInputs {
        assert!(matches!(call, OperatorCall::Rows(_)));
        StepInputs(vec![7.into()])
    }

    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        assert!(matches!(call, OperatorCall::Rows(_)));
        assert_eq!(inputs.len(), 0);
        Ok(node_shape("replacement"))
    }

    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<SelectedRecipe, OperatorFault> {
        assert!(matches!(call, OperatorCall::Rows(_)));
        assert_eq!(inputs.len(), 0);
        let operation = self.0.as_ref().ok_or(OperatorFault::NotRun)?;
        self.1.bind_item(operation, inputs)
    }
}
