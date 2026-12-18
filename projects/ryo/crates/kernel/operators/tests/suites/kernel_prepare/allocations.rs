//! Routing a projection fault must not allocate a recipe.
use crate::{row_allocations, run_factory, tables::Store};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort as _,
    operator_catalog::{
        errors::OperatorFault,
        types::{OperatorCall, OperatorName, ProjectArguments},
    },
    prepare::types::PlanInput,
};

#[test]
fn selected_projection_rejects_missing_input_without_allocating() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selected_projection_rejects_missing_input_without_allocating"
    )) {
        return;
    }
    let tree = run_factory::empty_tree();
    let words = crate::kernel_fixture::symbols(Off);
    let router = ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
        run_factory::kernels(words.clone(), Off),
        OperatorName::Project,
        run_factory::kernels(words.clone(), Off),
        Off,
    );
    let mut work = run_factory::restore(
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
