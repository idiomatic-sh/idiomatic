//! Routing a projection fault must not allocate a recipe.
use crate::{builder, row_allocations, tables::Store};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort as _,
    operator_catalog::{
        errors::OperatorFault,
        types::{OperatorCall, OperatorName, ProjectArguments},
    },
    prepare::types::PlanInput,
    worker::interface::WorkerServicePort as _,
};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

#[test]
fn selected_projection_rejects_missing_input_without_allocating() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selected_projection_rejects_missing_input_without_allocating"
    )) {
        return;
    }
    let tree = builder::empty_tree();
    let words = ryo_symbols::factory::new(Off);
    let router = builder::worker(Off, tree.lookup().clone()).replace::<Store, _, _>(
        builder::kernels(words.clone(), Off),
        OperatorName::Project,
        builder::kernels(words.clone(), Off),
    );
    let mut work = builder::restore(
        tree,
        words,
        &OperatorCall::Project(ProjectArguments {
            from: 0.into(),
            columns: vec![row_allocations::name("id")],
        }),
        [PlanInput::Relation(0.into())],
        &[row_allocations::shape(&["id"])],
        vec![],
        Off,
    )
    .expect("valid projection");
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let result = std::hint::black_box(router.prepare(
        &work.plan,
        work.node,
        &[],
        &[],
        &mut work.context.dictionary,
    ));
    let after = HeapStats::get();
    assert!(matches!(result, Err(OperatorFault::MissingInput)));
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
