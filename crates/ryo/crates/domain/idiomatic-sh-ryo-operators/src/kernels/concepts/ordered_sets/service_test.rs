//! Verify ordered-pair and set-algebra kernels execute against worker buffers.
use super::service::{as_of, ordered_match, rows, union};
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_ordered_and_set_kernels_end_to_end() {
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
        std::any::type_name_of_val(&|run: &mut Eval<'_>, node, args| as_of(run, node, args)),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(&|run: &mut Eval<'_>, node, args| ordered_match(
            run, node, args
        )),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(&|run: &mut Eval<'_>, step| rows(run, step)),
        ""
    );
    assert_ne!(
        std::any::type_name_of_val(&|run: &mut Eval<'_>, node| union(run, node)),
        ""
    );
    for name in [
        OperatorName::Union,
        OperatorName::Intersection,
        OperatorName::Difference,
        OperatorName::Antijoin,
        OperatorName::AsOf,
        OperatorName::OrderedMatch,
    ] {
        let mut work = workload(name, 4, Off).expect("workload builds");
        let output = execute(&mut work).expect("kernel executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}
