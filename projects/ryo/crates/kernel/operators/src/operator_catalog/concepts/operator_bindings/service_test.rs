//! Exercise producer order, projected names and the actual bound ordinals.
use self::projection::fixtures::Projection;
use super::interface::OperatorBindingsServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::recording::Recorder;
use ryo_table::table::types::CellKind;

mod projection;

#[test]
fn native_bindings_preserve_order_and_reject_missing_shapes() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "bindings",
        events: events.clone(),
    }));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::operator_bindings::service::sources",
            2
        )
    );
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::operator_bindings::service::shape_of",
            3
        )
    );
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::operator_bindings::service::bind_item",
            3
        )
    );
}

impl From<&SelectedRecipe> for Projection {
    fn from(recipe: &SelectedRecipe) -> Self {
        let SelectedRecipe::Ready(step) = recipe else {
            panic!("a prepared projection is required")
        };
        let BoundOperation::Columns(fields) = &step.as_ref().data else {
            panic!("a projection must retain its column order")
        };
        Self(fields.iter().copied().map(u32::from).collect())
    }
}

fn check(service: &impl OperatorBindingsServicePort) {
    let project = OperatorCall::Project(ProjectArguments {
        from: 7.into(),
        columns: vec!["2".to_owned().into(), "0".to_owned().into()],
    });
    let other = OperatorCall::Project(ProjectArguments {
        from: 1.into(),
        columns: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(3);
    let expected = Ok(crate::cases::projected(&[
        ("2", CellKind::Number),
        ("0", CellKind::Number),
    ]));
    assert_eq!(service.sources(&project), StepInputs(vec![7.into()]));
    assert_eq!(service.sources(&other), StepInputs(vec![1.into()]));
    assert_eq!(service.shape_of(&project, &[&shape]), expected);
    assert_eq!(
        service.shape_of(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service
            .bind_item(&project, &[])
            .map(|recipe| Projection::from(&recipe)),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.shape_of(&other, &[&shape]),
        Ok(crate::cases::projected(&[("0", CellKind::Number)]))
    );
    assert_eq!(
        service
            .bind_item(&other, &[&shape])
            .map(|recipe| Projection::from(&recipe)),
        Ok(Projection(vec![0]))
    );
    assert_eq!(
        service
            .bind_item(&project, &[&shape])
            .map(|recipe| Projection::from(&recipe)),
        Ok(Projection(vec![2, 0]))
    );
}
