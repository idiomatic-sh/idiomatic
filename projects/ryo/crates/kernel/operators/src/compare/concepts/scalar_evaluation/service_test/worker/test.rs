//! Verify the selected mapping and observer before a dictionary has been opened.
use crate::compare::types::Function;
use crate::observation::interface::ObservationServicePort;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::scalar_selection::service_test::Remap;
use instrumentation::recording::Recorder;

#[test]
fn workers_retain_independent_function_choices_and_observers() {
    let recorder = Recorder::default();
    let functions = crate::scalar_selection::factory::new(ScanRecorder {
        scope: "selection",
        events: recorder.clone(),
    });
    let suffix = functions.select(Function::EndsWith);
    let first = super::super::super::factory::new(recorder, Remap(Function::StartsWith, suffix));
    check(&first, 1, Function::EndsWith);
    check(
        &super::super::super::factory::new(
            Recorder::default(),
            Remap(Function::StartsWith, functions.select(Function::Matches)),
        ),
        0,
        Function::Matches,
    );
    check(&first, 2, Function::EndsWith);
}

fn check(
    worker: &(
         impl ObservationServicePort<Kit = Recorder> + ScalarBindingsServicePort<Selection = Remap>
     ),
    calls: u64,
    selected: Function,
) {
    assert_eq!(
        worker.operation_observer(),
        &Calls("ryo_operators::scalar_selection::service::select", calls)
    );
    assert_eq!(
        worker.selected_functions(),
        &Remap(Function::StartsWith, selected)
    );
    assert_eq!(
        worker.selected_functions().select(Function::StartsWith),
        selected
    );
    assert_eq!(
        worker.selected_functions().select(Function::Lower),
        Function::Lower
    );
}
