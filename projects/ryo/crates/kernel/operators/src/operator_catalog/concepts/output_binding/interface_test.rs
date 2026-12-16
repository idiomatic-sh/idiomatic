//! Open the same typed loans as the worker from item-specific tests.
use super::interface::OutputBindingServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::RestrictedTarget;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::restricted::{
    factory as restricted, interface::RestrictedServicePort as _,
};
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionColumns;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::test_tables::{Store, TestTable, TestWriter};
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::Cell;
use std::ops::Index;

/// Open the worker's publication operation for a supplied frame.
pub(crate) fn base<'a, Worker, S>(
    worker: &'a Worker,
    buffers: &'a mut FileBuffers<S>,
) -> Worker::Base<'a, S>
where
    Worker: WorkerPoliciesServicePort,
    S: Tables,
{
    Worker::Base::from((worker, buffers))
}

/// Lend an active store and ordered readers to the selected union.
pub(crate) fn union<'a, 'table, Worker, S>(
    worker: &'a Worker,
    store: &'a mut S,
    sources: &'a [UnionSource<S::Reader<'table>>],
) -> Worker::Union<'a, 'table, S>
where
    Worker: OutputBindingServicePort,
    S: Tables + 'table,
    'table: 'a,
{
    Worker::Union::from((worker.output_policy(), store, sources))
}

/// Keep pairing and observation unchanged while rejecting union writes.
struct RejectUnion<'a, W>(&'a W, Cell<usize>);

impl<W: ObservationServicePort> ObservationServicePort for RejectUnion<'_, W> {
    type Kit = W::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}

impl<W: PairedBindingServicePort> PairedBindingServicePort for RejectUnion<'_, W> {
    type PairKit = W::PairKit;
    type Matcher = W::Matcher;
    type Policy = W::Policy;
    fn pair_policy(&self) -> &Self::Policy {
        self.0.pair_policy()
    }
    type Pair<'a, L, R, T, const N: usize>
        = W::Pair<'a, L, R, T, N>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        T: RowWriteServicePort + 'a;
}

impl<W: ObservationServicePort> OutputBindingServicePort for RejectUnion<'_, W> {
    type Policy = Self;
    fn output_policy(&self) -> &Self {
        self
    }
    type Rows<'a, Writer>
        = RowsWriter<'a, Self, Writer>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
    type Union<'a, 'table, S>
        = Refusal<'a, S>
    where
        Self: 'a,
        'table: 'a,
        S: Tables + 'table;
}

struct Refusal<'a, S>(&'a Cell<usize>, &'a mut S);

impl<'a, 'table: 'a, W, S: Tables + 'table>
    From<(
        &'a RejectUnion<'_, W>,
        &'a mut S,
        &'a [UnionSource<S::Reader<'table>>],
    )> for Refusal<'a, S>
{
    fn from(
        (owner, store, sources): (
            &'a RejectUnion<'_, W>,
            &'a mut S,
            &'a [UnionSource<S::Reader<'table>>],
        ),
    ) -> Self {
        assert_eq!(sources.len(), 2);
        Self(&owner.1, store)
    }
}

impl<S: Tables> UnionKernelServicePort for Refusal<'_, S> {
    type Table = S::Table;
    type Prepared = S::Prepared;
    fn union(
        self,
        _prepared: &S::Prepared,
        layout: UnionColumns<'_>,
        _numbers: &mut Vec<RowNumber>,
    ) -> Result<S::Table, OperatorFault> {
        assert!(matches!(layout, UnionColumns::Restricted(_)));
        let Self(calls, _store) = self;
        calls.set(calls.get() + 1);
        Err(OperatorFault::WrongOperation)
    }
}

#[test]
fn restricted_union_uses_the_selected_writer() {
    let work = test_operations::workload(OperatorName::Union, 3, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let worker = test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let refusing = RejectUnion(&worker, Cell::new(0));
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let mut first = [0_u64; 10];
    first[0] = 2;
    let mut second = first;
    second[3] = 7;
    let left = &TestTable::from_rows(&node.shape, &[&first]);
    let right = &TestTable::from_rows(&node.shape, &[&first, &second, &[0; 10]]);
    let inputs = [buffers.store.read(left), buffers.store.read(right)];
    let keys = buffers.store.each_key(left, 0.into());
    let target = || RestrictedTarget {
        id: work.node,
        node,
        column: 0.into(),
        keys: keys.clone(),
    };
    let order = (0..10_u32).map(ColumnNumber::from).collect::<Vec<_>>();
    let fault = restricted::new(&Off, &refusing, &mut buffers, &inputs)
        .apply_union_probe(target(), &order)
        .err();
    assert_eq!(fault, Some(OperatorFault::WrongOperation));
    assert_eq!(refusing.1.get(), 1);
    let result = restricted::new(&Off, &worker, &mut buffers, &inputs)
        .apply_union_probe(target(), &order)
        .unwrap();
    let AntiPhase::Unwind {
        current: Some(table),
    } = result
    else {
        panic!("expected the distinct union")
    };
    assert_eq!(table.rows_as_words(), [first, second]);
    assert_eq!(refusing.1.get(), 1);
}

fn rows<'a, Worker>(worker: &'a Worker, out: &'a mut TestWriter) -> Worker::Rows<'a, TestWriter>
where
    Worker: OutputBindingServicePort,
{
    Worker::Rows::from((worker.output_policy(), out))
}

#[test]
fn outputs_retain_the_selected_worker_and_destination() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let first = Recorder::default();
    let second = Recorder::default();
    let left_worker = test_kernels::worker(ryo_symbols::factory::new(Off), first.clone());
    let right_worker = test_kernels::worker(ryo_symbols::factory::new(Off), second.clone());
    let mut left = TestWriter::new(&shape);
    let mut right = TestWriter::new(&shape);
    let one = rows(&left_worker, &mut left);
    let two = rows(&right_worker, &mut right);
    two.write_rows(&[Box::new([21_u32.into()])]);
    let point = "ryo_operators::operator_catalog::collections::operators::rows::item::run";
    let thread = std::thread::current().id();
    assert_eq!(
        second.snapshot().unwrap().threads[&thread].points[point].calls,
        1
    );
    assert!(
        first
            .snapshot()
            .unwrap()
            .threads
            .values()
            .all(|data| !data.points.contains_key(point))
    );
    one.write_rows(&[Box::new([13_u32.into()])]);
    assert_eq!(
        first.snapshot().unwrap().threads[&thread].points[point].calls,
        1
    );
    assert_eq!(left.finish().rows_as_words(), [[13]]);
    assert_eq!(right.finish().rows_as_words(), [[21]]);
}
