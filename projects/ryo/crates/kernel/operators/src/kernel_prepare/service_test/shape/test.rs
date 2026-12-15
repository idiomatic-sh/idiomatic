//! Projection resolves columns from the provided input schema.
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn shape_routing_observes_the_replacement_and_fallback() {
    let recorder = Recorder::default();
    check(&super::super::super::factory::new::<Store, _, _>(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        OperatorName::Project,
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        recorder.clone(),
    ));
    let report = recorder.snapshot().expect("shape calls finished");
    let point = &report.threads[&std::thread::current().id()].points["ryo_operators::kernel_prepare::service::shape_of"];
    assert_eq!(point.outcomes["Succeeded"], 2);
    assert_eq!(point.outcomes["Failed"], 2);
}

fn check(service: &impl OperatorShapeServicePort<OperatorCall>) {
    let (input, project, union) = crate::kernels::service_test::unary();
    let expected = input.clone();
    assert_eq!(service.shape_of(&project, &[&input]), Ok(expected));
    assert_eq!(
        service.shape_of(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.shape_of(&union, &[&input, &input]),
        Ok(input.clone())
    );
    assert_eq!(
        service.shape_of(&union, &[&input]),
        Err(OperatorFault::MissingInput)
    );
}
