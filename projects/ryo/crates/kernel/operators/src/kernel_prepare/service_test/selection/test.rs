//! Both preparation branches validate projection input and preserve the selected name.
use crate::compare::types::Function;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::SelectionPolicies;
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::test_tables::Store;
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
        crate::kernel_fixture::symbols(Off),
        ScanRecorder {
            scope: "primary",
            events: primary.clone(),
        },
    );
    let second = crate::test_worker::kernels(
        crate::kernel_fixture::symbols(Off),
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
    check_projection(&router);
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

fn check_projection(worker: &impl KernelPrepareServicePort) {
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
            .map(|step| OperatorName::from(&step)),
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
            .map(|step| OperatorName::from(&step)),
        Err(OperatorFault::MissingInput)
    );
}

/// Distinct scalar choices reveal a replacement leaking into the router's vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PrefixChoice(Function);
impl ScalarSelectionServicePort for PrefixChoice {
    fn select(&self, function: Function) -> Function {
        if function == Function::StartsWith {
            self.0
        } else {
            function
        }
    }
}

fn kernel(choice: Function) -> impl KernelsServicePort<Store, Selection = PrefixChoice> {
    let words = crate::kernel_fixture::symbols(Off);
    crate::kernels::factory::new(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off),
            crate::compare::factory::new(
                crate::run_factory::evaluation(PrefixChoice(choice), &Off),
                Off,
            ),
            crate::compare::concepts::binding::factory::new(Off, words.clone()),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::selection_access::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        crate::run_factory::execution(Off, words),
    )
}

#[test]
fn replacement_cannot_change_the_primary_scalar_vocabulary() {
    check(&super::super::super::factory::new(
        kernel(Function::EndsWith),
        OperatorName::Project,
        kernel(Function::StartsWith),
        Off,
    ));
}
fn check(
    worker: &(impl KernelPrepareServicePort + ScalarBindingsServicePort<Selection = PrefixChoice>),
) {
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 1, Off).expect("projection");
    let input = &Index::index(work.plan.as_ref(), work.node).source_shapes[0];
    assert_eq!(
        worker.selected_functions(),
        &PrefixChoice(Function::EndsWith)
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
            .map(|step| OperatorName::from(&step)),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        worker
            .prepare(
                &work.plan,
                work.node,
                &[input],
                &[],
                &mut work.context.dictionary
            )
            .map(|step| OperatorName::from(&step)),
        Ok(OperatorName::Project)
    );
    // A literal operator has no sources. The same empty input list that
    // rejected the routed projection must succeed through the primary binder.
    let mut literals = crate::test_operations::workload(OperatorName::Rows, 2, Off).expect("rows");
    assert_eq!(
        worker
            .prepare(
                &literals.plan,
                literals.node,
                &[],
                &[],
                &mut literals.context.dictionary,
            )
            .map(|step| OperatorName::from(&step)),
        Ok(OperatorName::Rows)
    );
    assert_eq!(
        worker.selected_functions().select(Function::StartsWith),
        Function::EndsWith
    );
    assert_eq!(
        worker.selected_functions().select(Function::Lower),
        Function::Lower
    );
}
