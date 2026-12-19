//! Check the independently selected base writer and its failure path.
use super::super::super::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::output_binding::{
    interface::{OutputBindingServicePort, OutputPolicies},
    interface_test as outputs,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;

#[test]
fn published_base_and_failed_read_use_the_chosen_output_worker() {
    const BASE: &str = "ryo_operators::operator_catalog::collections::operators::base::item::run";
    let writes = Recorder::default();
    let sets = Recorder::default();
    check(&super::super::super::factory::new(
        ScanRecorder {
            scope: "sets",
            events: sets.clone(),
        },
        crate::run_factory::paired_columns(Off),
        crate::run::concepts::writers::factory::new(Off),
        crate::operator_catalog::concepts::output_binding::factory::new(
            ScanRecorder {
                scope: "outputs",
                events: writes.clone(),
            },
            BaseWriter::default(),
            RowsWriter::default(),
            UnionWriter::default(),
        ),
    ));
    assert_eq!(writes, Calls(BASE, 2));
    assert_eq!(sets, Calls(BASE, 0));
}

fn check<Base, Rows, Union>(
    service: &(
         impl OrderedSetsBindingServicePort<
        Outputs: OutputBindingServicePort<
            OutputPolicy = OutputPolicies<ScanRecorder, Base, Rows, Union>,
        >,
    > + ObservationServicePort<Kit = ScanRecorder>
     ),
) {
    assert_eq!(service.operation_observer().scope, "sets");
    assert_eq!(service.outputs().output_policy().observer.scope, "outputs");
    let mut buffers = FileBuffers::from(Store::<true>::default());
    let rows = 1_usize.into();
    let mark = 0_usize.into();
    let missing =
        outputs::base(service.outputs(), &mut buffers).finish_base(OnceCell::new(), rows, mark);
    assert!(matches!(missing, Err(OperatorFault::NotRun)));
    let source = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[13]]);
    let published = outputs::base(service.outputs(), &mut buffers)
        .finish_base(OnceCell::from(source), rows, mark)
        .unwrap();
    let NodeTable::Materialized(TableHandle::Lent(table)) = published.0 else {
        panic!("the source table must be lent without a temporary");
    };
    assert_eq!(table.rows_as_words(), [[13]]);
}
