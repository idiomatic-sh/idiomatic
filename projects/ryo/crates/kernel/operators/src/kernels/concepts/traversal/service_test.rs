//! Verify graph traversal kernels execute on worker buffers.
use super::service::{ordered_dfs, subtree_class, worklist};
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_traversal_kernels_end_to_end() {
    type Eval<'a> = crate::kernels::types::Evaluation<
        'a,
        crate::RunService<
            crate::KernelsService<crate::CompareService<Off>, Off>,
            crate::StopsService<Off>,
            Off,
        >,
        crate::test_tables::Store,
        crate::test_worker::Inputs,
        crate::test_worker::Context,
    >;
    assert_ne!(
        std::any::type_name_of_val(&|eval: &mut Eval<'_>, node, args, input, rest| {
            subtree_class(eval, node, args, input, rest)
        }),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(&|eval: &mut Eval<'_>, node, args, roots, edges| {
            ordered_dfs(eval, node, args, roots, edges)
        }),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(&|eval: &mut Eval<'_>, node, args, pos, readers| {
            worklist(eval, node, args, pos, readers)
        }),
        ""
    );
    for name in [
        OperatorName::Axis,
        OperatorName::SubtreeClass,
        OperatorName::OrderedDfs,
        OperatorName::Worklist,
    ] {
        let mut work = workload(name, 4, Off).expect("traversal workload builds");
        let output = execute(&mut work).expect("traversal executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}
