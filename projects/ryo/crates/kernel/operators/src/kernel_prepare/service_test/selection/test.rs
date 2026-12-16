//! Both preparation branches validate projection input and preserve the selected name.
use crate::compare::types::Function;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::ops::Index;

#[test]
fn unselected_operator_uses_the_original_binder() {
    check_routing(OperatorName::Rows, false);
}

#[test]
fn replacement_binds_the_selected_operator_without_replacing_scalar_selection() {
    check_routing(OperatorName::Project, true);
}

fn check_routing(replaced: OperatorName, routes_project: bool) {
    let primary = Recorder::default();
    let selected = Recorder::default();
    let first = crate::test_worker::kernels(
        ryo_symbols::factory::new(Off),
        ScanRecorder {
            scope: "primary",
            events: primary.clone(),
        },
    );
    let second = crate::test_worker::kernels(
        ryo_symbols::factory::new(Off),
        ScanRecorder {
            scope: "replacement",
            events: selected.clone(),
        },
    );
    let router = super::super::super::factory::new(first, replaced, second, Off);
    check_vocabulary(&router);
    assert_eq!(
        primary,
        Calls("ryo_operators::scalar_selection::service::select", 2)
    );
    assert_eq!(
        selected,
        Calls("ryo_operators::scalar_selection::service::select", 0)
    );
    let point_name = "operators.prepare.project";
    assert_eq!(primary, Calls(point_name, 0));
    assert_eq!(selected, Calls(point_name, 0));
    check(&router);
    check_vocabulary(&router);
    assert_eq!(
        primary,
        Calls("ryo_operators::scalar_selection::service::select", 4)
    );
    assert_eq!(
        selected,
        Calls("ryo_operators::scalar_selection::service::select", 0)
    );
    let (active, idle) = if routes_project {
        (selected, primary)
    } else {
        (primary, selected)
    };
    let snapshot = active.snapshot().expect("chosen binder completed");
    let point = &snapshot.threads[&std::thread::current().id()].points[point_name];
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(idle, Calls(point_name, 0));
    if !routes_project {
        assert!(
            idle.snapshot()
                .expect("idle replacement")
                .threads
                .is_empty()
        );
    }
}

fn check_vocabulary(
    worker: &impl ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
) {
    assert_eq!(
        worker.selected_functions().select(Function::StartsWith),
        Function::StartsWith
    );
    assert_eq!(
        worker.selected_functions().select(Function::Lower),
        Function::Lower
    );
}

fn check(worker: &impl KernelPrepareServicePort) {
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 1, Off).expect("project");
    let input = &Index::index(work.plan.as_ref(), work.node).source_shapes[0];
    assert_eq!(
        worker
            .prepare(
                &work.plan,
                work.node,
                &[input],
                &[],
                &mut work.context.dictionary
            )
            .map(|step| step.as_ref().name),
        Ok(OperatorName::Project)
    );
    assert_eq!(
        worker
            .prepare(
                &work.plan,
                work.node,
                &[],
                &[],
                &mut work.context.dictionary
            )
            .map(|step| step.as_ref().name),
        Err(OperatorFault::MissingInput)
    );
}
