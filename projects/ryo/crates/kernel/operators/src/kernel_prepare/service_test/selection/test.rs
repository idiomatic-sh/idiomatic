//! Both preparation branches validate projection input and preserve the selected name.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::ops::Index;

#[test]
fn unselected_operator_uses_the_original_binder() {
    let primary = Recorder::default();
    let selected = Recorder::default();
    let first = crate::test_worker::kernels(ryo_symbols::factory::new(Off), primary.clone());
    let second = crate::test_worker::kernels(ryo_symbols::factory::new(Off), selected.clone());
    check(&super::super::super::factory::new::<Store, _, _>(
        first,
        OperatorName::Rows,
        second,
        Off,
    ));
    let snapshot = primary.snapshot().expect("original binder completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.prepare.project"];
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
    assert!(
        selected
            .snapshot()
            .expect("idle replacement")
            .threads
            .is_empty()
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
