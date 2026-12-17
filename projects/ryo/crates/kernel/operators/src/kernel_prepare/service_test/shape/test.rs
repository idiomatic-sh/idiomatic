//! Projection resolves columns from the provided input schema.
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn shape_routing_observes_the_replacement_and_fallback() {
    let recorder = Recorder::default();
    check(&super::super::super::factory::new(
        crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        OperatorName::Project,
        crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        recorder.clone(),
    ));
    let report = recorder.snapshot().expect("shape calls finished");
    let point = &report.threads[&std::thread::current().id()].points["ryo_operators::kernel_prepare::service::shape_of"];
    assert_eq!(point.outcomes["Succeeded"], 2);
    assert_eq!(point.outcomes["Failed"], 2);
}

fn check(service: &impl OperatorShapeServicePort<OperatorCall>) {
    let (input, project, union) = crate::kernels::service_test::unary();
    let expected = Shape::from(vec![ShapeColumn {
        name: String::from("item").into(),
        kind: CellKind::Number,
    }]);
    assert_eq!(input, expected);
    assert_eq!(service.shape_of(&project, &[&input]), Ok(expected.clone()));
    assert_eq!(
        service.shape_of(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(service.shape_of(&union, &[&input, &input]), Ok(expected));
    assert_eq!(
        service.shape_of(&union, &[&input]),
        Err(OperatorFault::MissingInput)
    );
}
