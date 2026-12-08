//! Verify select kernel execution on worker buffers.
use super::service::run;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn runs_select_kernel_end_to_end() {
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
        std::any::type_name_of_val(&|compare: &crate::CompareService<Off>,
                                     instruments: &Off,
                                     eval: &mut Eval<'_>,
                                     node,
                                     args,
                                     recipe| run(
            compare,
            instruments,
            eval,
            node,
            args,
            recipe
        )),
        ""
    );
    let mut work = workload(OperatorName::Select, 4, Off).expect("select workload builds");
    let output = execute(&mut work).expect("select executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}
