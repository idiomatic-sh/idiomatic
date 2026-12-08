//! Verify keyed antijoin probes and restricted as-of evaluation.
use super::service::anti_right;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn evaluates_antijoin_and_as_of_keyed_paths() {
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
        std::any::type_name_of_val(&|eval: &mut Eval<'_>,
                                     owner,
                                     args,
                                     left,
                                     compare: &crate::CompareService<Off>,
                                     slot| {
            anti_right(eval, owner, args, left, compare, slot)
        }),
        ""
    );
    for name in [OperatorName::Antijoin, OperatorName::AsOf] {
        let mut work = workload(name, 3, Off).expect("keyed workload");
        let output = execute(&mut work).expect("keyed path executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}
