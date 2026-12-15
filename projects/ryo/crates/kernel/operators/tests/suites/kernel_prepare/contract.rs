//! The selected operation and the fallback must reach different binders.
use crate::{builder, operations, tables::Store};
use instrumentation::{Off, recording::Recorder};
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort as _,
    operator_catalog::{errors::OperatorFault, types::OperatorName},
    worker::interface::WorkerServicePort as _,
};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

#[test]
fn replacement_binds_only_its_named_operation_and_propagates_faults() {
    let primary = Recorder::default();
    let selected = Recorder::default();
    let tree = builder::empty_tree();
    let words = ryo_symbols::factory::new(Off);
    let router = builder::worker(Off, tree.lookup().clone()).replace::<Store, _, _>(
        builder::kernels(words.clone(), primary.clone()),
        OperatorName::Project,
        builder::kernels(words, selected.clone()),
    );
    let shape = operations::schema();
    for name in [OperatorName::Base, OperatorName::Project] {
        let mut work = operations::workload(name, 2, Off).expect("valid operation");
        let _recipe = router
            .prepare(
                &work.plan,
                work.node,
                &[&shape],
                &[],
                &mut work.context.dictionary,
            )
            .expect("resolved input");
        if name == OperatorName::Project {
            assert!(matches!(
                router.prepare(
                    &work.plan,
                    work.node,
                    &[],
                    &[],
                    &mut work.context.dictionary
                ),
                Err(OperatorFault::MissingInput)
            ));
        }
    }
    let thread = std::thread::current().id();
    let fallback = primary.snapshot().expect("primary complete");
    let replacement = selected.snapshot().expect("replacement complete");
    let base = &fallback.threads[&thread].points;
    let project = &replacement.threads[&thread].points;
    assert_eq!(base["operators.prepare.base"].calls, 1);
    assert!(!base.contains_key("operators.prepare.project"));
    assert_eq!(project["operators.prepare.project"].calls, 2);
    assert!(!project.contains_key("operators.prepare.base"));
}
