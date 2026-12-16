//! Selection must retain the authored identity, including between different result kinds.
use super::interface::ScalarSelectionServicePort;
use crate::compare::types::Function;
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::recording::Recorder;

#[test]
fn native_selection_preserves_names_and_uses_the_supplied_observer() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "selection",
        events: events.clone(),
    }));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::compare::concepts::scalar_selection::service::select",
            4
        )
    );
}

fn check(service: &impl ScalarSelectionServicePort) {
    assert_eq!(service.select(Function::StartsWith), Function::StartsWith);
    assert_eq!(service.select(Function::EndsWith), Function::EndsWith);
    assert_eq!(service.select(Function::Lower), Function::Lower);
    assert_eq!(service.select(Function::GlobAny), Function::GlobAny);
}
