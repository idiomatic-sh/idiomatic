//! A projection needs only the boxed ordinals, independent of input width.
use crate::{
    builder,
    row_allocations::{name, shape},
};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::{
    kernel_prepare::interface::KernelPrepareServicePort as _,
    operator_catalog::types::{OperatorCall, ProjectArguments},
    prepare::types::PlanInput,
};
use ryo_table::table::schema::ColumnNumber;

#[test]
fn projection_retains_only_the_four_selected_ordinals() {
    if !crate::isolated(concat!(
        module_path!(),
        "::projection_retains_only_the_four_selected_ordinals"
    )) {
        return;
    }
    let words = ryo_symbols::factory::new(Off);
    let kernels = builder::kernels(words.clone(), Off);
    let source = shape(&["id", "parent", "file", "line", "start", "end"]);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: ["file", "end", "start", "id"].map(name).to_vec(),
    });
    let mut work = builder::restore(
        builder::empty_tree(),
        words,
        &call,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&source),
        vec![],
        Off,
    )
    .expect("valid projection");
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
        size_of::<[ColumnNumber; 4]>()
    );
    drop(recipe);
    assert_eq!(HeapStats::get().curr_bytes, before.curr_bytes);
}
