//! A projection needs only the boxed ordinals, independent of input width.
use crate::{row_allocations, run_factory};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort as _,
    operator_catalog::types::{OperatorCall, ProjectArguments},
    prepare::types::{ColumnSet, PlanInput},
};

#[test]
fn projection_retains_only_the_four_selected_ordinals() {
    if !crate::isolated(concat!(
        module_path!(),
        "::projection_retains_only_the_four_selected_ordinals"
    )) {
        return;
    }
    let words = crate::kernel_fixture::symbols(Off);
    let kernels = run_factory::kernels(words.clone(), Off);
    let source = row_allocations::shape(&["id", "parent", "file", "line", "start", "end"]);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: ["file", "end", "start", "id"]
            .map(row_allocations::name)
            .to_vec(),
    });
    let mut work = run_factory::restore(
        run_factory::empty_tree(),
        words,
        &call,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&source),
        vec![],
        Off,
    )
    .expect("valid projection");
    let ordinals = ColumnSet([2.into(), 5.into(), 4.into(), 0.into()].into());
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let recipe = std::hint::black_box(kernels.prepare(
        &work.plan,
        work.node,
        &[&source],
        &[],
        &mut work.context.dictionary,
    ))
    .expect("bound projection");
    let bound = HeapStats::get();
    assert_eq!(bound.total_blocks - before.total_blocks, 1);
    assert_eq!(
        bound.curr_bytes - before.curr_bytes,
        size_of_val(ordinals.0.as_ref())
    );
    drop(recipe);
    assert_eq!(HeapStats::get().curr_bytes, before.curr_bytes);
}
