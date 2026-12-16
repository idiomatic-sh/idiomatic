//! A writer binding must retain the observer supplied by the caller.
use super::interface::OutputBindingServicePort;
use crate::compare::service_test::Calls;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;
use instrumentation::recording::Recorder;

#[test]
fn output_uses_the_supplied_observer() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    assert_eq!(kit, Calls("output.binding", 1));
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::operator_catalog::concepts::output_binding::service::output_policy",
            1
        )
    );
}

fn check(service: &(impl OutputBindingServicePort + ObservationServicePort)) {
    let _policy = service.output_policy();
    service
        .operation_observer()
        .measure("output.binding".into(), || ());
}
