//! A writer binding must retain the observer supplied by the caller.
use super::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::service_test::Calls;
use crate::run::service_test::ScanRecorder;
use instrumentation::recording::Recorder;

#[test]
fn output_uses_the_supplied_observer() {
    let kit = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "writer",
        events: kit.clone(),
    }));
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::operator_catalog::concepts::output_binding::service::output_policy",
            1
        )
    );
}

fn check(service: &(impl OutputBindingServicePort + ObservationServicePort<Kit = ScanRecorder>)) {
    assert_eq!(service.operation_observer().scope, "writer");
    let _selected = service.output_policy();
}
