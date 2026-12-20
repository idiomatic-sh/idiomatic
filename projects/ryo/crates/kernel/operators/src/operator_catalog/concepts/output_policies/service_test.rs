//! Behavioral proof of `OutputPoliciesService` base, literal rows, and union writers.
use super::interface::OutputPoliciesServicePort as _;
use crate::frame_owner;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::output_binding::interface::{
    BaseOutputServicePort, OutputBindingServicePort, RowsOutputServicePort, UnionOutputServicePort,
};
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::{Store, TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;

const POLICY: &str =
    "ryo_operators::operator_catalog::concepts::output_policies::service::output_policy";
const BASE: &str =
    "ryo_operators::operator_catalog::concepts::output_policies::service::finish_base";
const ROWS: &str =
    "ryo_operators::operator_catalog::concepts::output_policies::service::write_rows";
const UNION: &str = "ryo_operators::operator_catalog::concepts::output_policies::service::union";

#[test]
fn output_policies_executes_base_rows_and_union_with_supplied_observer() {
    let events = Recorder::default();
    let service = super::factory::new(ScanRecorder {
        scope: "outputs",
        events: events.clone(),
    });
    assert_eq!(service.observer().scope, "outputs");
    assert_eq!(service.operation_observer().scope, "outputs");
    check(&service);
    assert_eq!(events, Calls(POLICY, 3));
    assert_eq!(events, Calls(BASE, 1));
    assert_eq!(events, Calls(ROWS, 1));
    assert_eq!(events, Calls(UNION, 1));
}

fn check<O>(service: &O)
where
    O: OutputBindingServicePort,
{
    let sym_shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut rows_out = TestWriter::new(&sym_shape);
    <O::Rows as RowsOutputServicePort<_>>::Writer::from((service.output_policy(), &mut rows_out))
        .write_rows(&[Box::new([11_u32.into()]), Box::new([22_u32.into()])]);
    assert_eq!(rows_out.finish().rows_as_words(), [[11], [22]]);

    let node_shape = Shape::from(vec![ShapeColumn {
        name: "node".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let base_table = TestTable::from_rows(&node_shape, &[&[7]]);
    let mut frame = frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let slot = OnceCell::from(base_table);
    let published = <O::Base as BaseOutputServicePort<_>>::Writer::from((
        service.output_policy(),
        frame.lend(),
    ))
    .finish_base(slot, RowCount::from(1_usize), Count::from(0_usize))
    .expect("finish base");
    assert!(matches!(
        published.0,
        NodeTable::Materialized(TableHandle::Lent(_))
    ));

    let left = TestTable::from_rows(&node_shape, &[&[1], &[2]]);
    let right = TestTable::from_rows(&node_shape, &[&[2], &[3]]);
    let sources = [
        UnionSource {
            input: 0.into(),
            reader: left.reader(),
        },
        UnionSource {
            input: 1.into(),
            reader: right.reader(),
        },
    ];
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&node_shape);
    let mut numbers = RowBuffer::default();
    let merged = <O::Union as UnionOutputServicePort<_>>::Writer::from((
        service.output_policy(),
        &mut store,
        sources.as_slice(),
    ))
    .union(
        &prepared,
        UnionColumns::Restricted(&[ColumnNumber::from(0_u32)]),
        &mut numbers,
    )
    .expect("union");
    assert_eq!(merged.rows_as_words(), [[1], [2], [3]]);
}
