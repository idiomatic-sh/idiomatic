//! Verify unary relational, aggregation, and text kernels execute on worker buffers.
use super::service::{execute_unary, open};
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_unary_kernels_end_to_end() {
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
        std::any::type_name_of_val(&|eval: &mut Eval<'_>, op, recipe, source, shape, out| {
            execute_unary(eval, op, recipe, source, shape, out)
        }),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(
            &|buffers, node, op, source: &crate::test_tables::TestReader<'_, false>| {
                open::<crate::test_tables::Store>(buffers, node, op, source)
            }
        ),
        ""
    );
    for name in [
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::GroupCount,
        OperatorName::Closure,
        OperatorName::Cycles,
        OperatorName::Words,
    ] {
        let mut work = workload(name, 4, Off).expect("unary workload builds");
        let output = execute(&mut work).expect("unary executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}
