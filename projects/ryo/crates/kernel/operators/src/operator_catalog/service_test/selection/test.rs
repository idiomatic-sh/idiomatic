//! Verify that selecting operators and asking for schema information use the same bindings.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::interface::OperatorCatalogServicePort;
use crate::operator_catalog::service_test;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind::Number;

/// A caller can supply producer order even when an operation is unavailable.
#[derive(Debug, PartialEq, Eq)]
struct Unavailable {
    sources: StepInputs,
    fault: OperatorFault,
}

impl OperatorBindingsServicePort for Unavailable {
    fn sources(&self, _: &OperatorCall) -> StepInputs {
        self.sources.clone()
    }
    fn shape_of(&self, _: &OperatorCall, _: &[&Shape]) -> Result<Shape, OperatorFault> {
        Err(self.fault.clone())
    }
    fn bind_item(&self, _: &OperatorCall, _: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        Err(self.fault.clone())
    }
}

#[test]
fn selected_operators_keep_the_callers_producers_and_refusal() {
    check(&super::super::super::factory::new(
        Unavailable {
            sources: StepInputs(vec![9.into()]),
            fault: OperatorFault::NotRun,
        },
        Off,
    ));
}

fn check(
    catalog: &(impl OperatorSelectionServicePort<Items = Unavailable> + OperatorCatalogServicePort),
) {
    let call = OperatorCall::Project(ProjectArguments {
        from: 7.into(),
        columns: vec![service_test::column("line")],
    });
    let input = service_test::schema(&[("line", Number)]);
    assert_eq!(
        catalog.selected_operators(),
        &Unavailable {
            sources: StepInputs(vec![9.into()]),
            fault: OperatorFault::NotRun,
        }
    );
    assert_eq!(catalog.inputs(&call), StepInputs(vec![9.into()]));
    assert_eq!(catalog.shape(&call, &[&input]), Err(OperatorFault::NotRun));
    assert_eq!(
        catalog
            .selected_operators()
            .bind_item(&call, &[&input])
            .unwrap_err(),
        OperatorFault::NotRun
    );
}
