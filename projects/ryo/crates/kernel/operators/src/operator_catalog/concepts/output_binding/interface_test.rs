//! Open the same typed loans as the worker from item-specific tests.
use super::interface::{
    BaseOutputServicePort, OutputBindingServicePort, RowsOutputServicePort, UnionOutputServicePort,
};
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::RestrictedTarget;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::union::types::UnionColumns;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::Publication;
use crate::test_tables::{PORTS, PortCall, Store, TestTable, TestWriter};
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table::types::{Count, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::OnceCell;
use std::ops::Index;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Open the worker's publication operation for a supplied frame.
pub(crate) fn base<'a, Worker, S>(
    worker: &'a Worker,
    buffers: &'a mut FileBuffers<S>,
) -> <Worker::Base as BaseOutputServicePort<Worker::OutputPolicy>>::Writer<'a, S>
where
    Worker: OutputBindingServicePort,
    S: Tables,
{
    <Worker::Base as BaseOutputServicePort<_>>::Writer::from((
        worker.output_policy(),
        FrameLoan(&mut *buffers),
    ))
}

/// Lend an active store and ordered readers to the selected union.
pub(crate) fn union<'a, 'table, Worker, S>(
    worker: &'a Worker,
    store: &'a mut S,
    sources: &'a [UnionSource<S::Reader<'table>>],
) -> <Worker::Union as UnionOutputServicePort<Worker::OutputPolicy>>::Writer<'a, 'table, S>
where
    Worker: OutputBindingServicePort,
    S: Tables + 'table,
    'table: 'a,
{
    <Worker::Union as UnionOutputServicePort<_>>::Writer::from((
        worker.output_policy(),
        store,
        sources,
    ))
}

/// Keep pairing and observation unchanged while rejecting writes.
#[derive(Clone)]
struct RejectOutputs<'a, W>(&'a W, Arc<AtomicUsize>);

/// Replace output behavior without replacing the selected worker's recorder.
pub(crate) fn refusing<W>(worker: &W) -> impl OutputBindingServicePort + Clone + Send + Sync
where
    W: ObservationServicePort + Clone + Sync,
{
    RejectOutputs(worker, Arc::default())
}

impl<W: ObservationServicePort> ObservationServicePort for RejectOutputs<'_, W> {
    type Kit = W::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}

impl<W: WorkerPoliciesServicePort + ObservationServicePort> WorkerPoliciesServicePort
    for RejectOutputs<'_, W>
{
    type Scans = W::Scans;
    type Writers = W::Writers;
    type Policies = W::Policies;
    fn policies(&self) -> &Self::Policies {
        self.0.policies()
    }
}

impl<W: PairedBindingServicePort> PairedBindingServicePort for RejectOutputs<'_, W> {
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

impl<W: ObservationServicePort> OutputBindingServicePort for RejectOutputs<'_, W> {
    type OutputPolicy = Self;
    fn output_policy(&self) -> &Self {
        self
    }
    type Base = Self;
    type Rows = Self;
    type Union = Self;
}
impl<W: ObservationServicePort> BaseOutputServicePort<Self> for RejectOutputs<'_, W> {
    type Writer<'a, S>
        = Refusal<'a, FrameLoan<&'a mut FileBuffers<S>>>
    where
        Self: 'a,
        S: Tables + 'a;
}
impl<W: ObservationServicePort> RowsOutputServicePort<Self> for RejectOutputs<'_, W> {
    type Writer<'a, Writer>
        = Refusal<'a, &'a mut Writer>
    where
        Self: 'a,
        Writer: RowWriteServicePort + 'a;
}
impl<W: ObservationServicePort> UnionOutputServicePort<Self> for RejectOutputs<'_, W> {
    type Writer<'a, 'table, S>
        = Refusal<'a, &'a mut S>
    where
        Self: 'a,
        'table: 'a,
        S: Tables + 'table;
}

struct Refusal<'a, S>(&'a AtomicUsize, S);

impl<'a, W, Output> From<(&'a RejectOutputs<'_, W>, Output)> for Refusal<'a, Output> {
    fn from((owner, out): (&'a RejectOutputs<'_, W>, Output)) -> Self {
        Self(&owner.1, out)
    }
}
impl<S: Tables> BaseKernelServicePort for Refusal<'_, FrameLoan<&mut FileBuffers<S>>> {
    type Table = S::Table;
    fn finish_base(
        self,
        slot: OnceCell<S::Table>,
        rows: RowCount,
        _mark: Count,
    ) -> Result<Publication<S::Table>, OperatorFault> {
        assert!(slot.get().is_some());
        assert_eq!(usize::from(rows), 1);
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        Err(OperatorFault::WrongBinding)
    }
}
impl<Writer: RowWriteServicePort> RowsKernelServicePort for Refusal<'_, &mut Writer> {
    fn write_rows(self, rows: &[Box<[TextId]>]) {
        let _previous = self.0.fetch_add(rows.len(), Ordering::Relaxed);
    }
}

impl<'a, 'table: 'a, W, S: Tables + 'table>
    From<(
        &'a RejectOutputs<'_, W>,
        &'a mut S,
        &'a [UnionSource<S::Reader<'table>>],
    )> for Refusal<'a, &'a mut S>
{
    fn from(
        (owner, store, sources): (
            &'a RejectOutputs<'_, W>,
            &'a mut S,
            &'a [UnionSource<S::Reader<'table>>],
        ),
    ) -> Self {
        assert_eq!(sources.len(), 2);
        Self(&owner.1, store)
    }
}

impl<S: Tables> UnionKernelServicePort for Refusal<'_, &mut S> {
    type Table = S::Table;
    type Prepared = S::Prepared;
    fn union(
        self,
        _prepared: &S::Prepared,
        layout: UnionColumns<'_>,
        _numbers: &mut RowBuffer,
    ) -> Result<S::Table, OperatorFault> {
        assert!(matches!(layout, UnionColumns::Restricted(_)));
        let Self(calls, _store) = self;
        let _previous = calls.fetch_add(1, Ordering::Relaxed);
        Err(OperatorFault::WrongOperation)
    }
}

#[test]
fn restricted_union_uses_the_selected_writer() {
    let work = test_operations::workload(OperatorName::Union, 3, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let refusing = RejectOutputs(&worker, Arc::default());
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
    let fault = crate::kernels::concepts::restricted::service_test::open(
        &crate::kernels::concepts::restricted::factory::new(Off),
        &refusing,
        &mut buffers,
        &inputs,
    )
    .apply_union_probe(target(), &order)
    .err();
    assert_eq!(fault, Some(OperatorFault::WrongOperation));
    assert_eq!(refusing.1.load(Ordering::Relaxed), 1);
    let result = crate::kernels::concepts::restricted::service_test::open(
        &crate::kernels::concepts::restricted::factory::new(Off),
        &worker,
        &mut buffers,
        &inputs,
    )
    .apply_union_probe(target(), &order)
    .unwrap();
    let AntiPhase::Unwind {
        current: Some(table),
    } = result
    else {
        panic!("expected the distinct union")
    };
    assert_eq!(table.rows_as_words(), [first, second]);
    assert_eq!(refusing.1.load(Ordering::Relaxed), 1);
}

fn rows<'a, Worker>(
    worker: &'a Worker,
    out: &'a mut TestWriter,
) -> <Worker::Rows as RowsOutputServicePort<Worker::OutputPolicy>>::Writer<'a, TestWriter>
where
    Worker: OutputBindingServicePort,
{
    <Worker::Rows as RowsOutputServicePort<_>>::Writer::from((worker.output_policy(), out))
}

#[test]
fn outputs_retain_the_selected_worker_and_destination() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let first = Recorder::default();
    let second = Recorder::default();
    let left_worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), first.clone());
    let right_worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), second.clone());
    let mut left = TestWriter::new(&shape);
    let mut right = TestWriter::new(&shape);
    let one = rows(&left_worker, &mut left);
    let two = rows(&right_worker, &mut right);
    let calls = |kit: &Recorder| {
        kit.snapshot()
            .unwrap()
            .threads
            .values()
            .filter_map(|thread| {
                thread
                    .points
                    .get("ryo_operators::operator_catalog::collections::operators::rows::item::run")
            })
            .map(|point| point.calls)
            .sum::<u64>()
    };
    let (before_left, before_right) = (calls(&first), calls(&second));
    two.write_rows(&[Box::new([21_u32.into()])]);
    assert_eq!(
        (calls(&first), calls(&second)),
        (before_left, before_right + 1)
    );
    one.write_rows(&[Box::new([13_u32.into()])]);
    assert_eq!(
        (calls(&first), calls(&second)),
        (before_left + 1, before_right + 1)
    );
    assert_eq!(left.finish().rows_as_words(), [[13]]);
    assert_eq!(right.finish().rows_as_words(), [[21]]);
}

#[test]
fn selected_policy_can_decline_base_publication_and_leave_a_literal_output_empty() {
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let refusing = RejectOutputs(&worker, Arc::default());
    let mut buffers = FileBuffers::from(Store::<true>::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: "symbol".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let table = TestTable::from_rows(&shape, &[&[17]]);
    // Existing inputs remain borrowed. Rejecting a publication cannot recycle
    // the table while its source still holds the original handle.
    let source = table.clone();
    let _prior = PORTS.replace(Some(Vec::new()));
    let result = base(&refusing, &mut buffers).finish_base(
        OnceCell::from(table),
        1_usize.into(),
        0_usize.into(),
    );
    assert!(matches!(result, Err(OperatorFault::WrongBinding)));
    assert_eq!(refusing.1.load(Ordering::Relaxed), 1);
    assert_eq!(buffers.store.pooled_tables(), 0);
    let trace = PORTS.take().expect("borrowed base trace");
    assert!(
        !trace
            .iter()
            .any(|event| matches!(event, PortCall::Release(_)))
    );
    assert_eq!(source.rows_as_words(), [[17]]);
    let mut out = TestWriter::new(&shape);
    rows(&refusing, &mut out).write_rows(&[Box::new([17_u32.into()])]);
    assert_eq!(refusing.1.load(Ordering::Relaxed), 2);
    assert_eq!(out.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

#[test]
fn refused_base_temporary_is_released_once_by_the_demand_session() {
    check_refusal(&crate::run::concepts::worker_recipe::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check_refusal<W>(policy: &W)
where
    W: WorkerRecipeServicePort,
{
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let refusing = RejectOutputs(&worker, Arc::default());
    let mut buffers = FileBuffers::from(Store::<true>::default());
    let table = TestTable::from_rows(&crate::test_dispatch::numeric_shape(1), &[&[23]]);
    let mark = Count::from(buffers.scratch.temporaries.len());
    buffers.scratch.temporaries.push(table.clone());
    let _prior = PORTS.replace(Some(Vec::new()));
    let result =
        base(&refusing, &mut buffers).finish_base(OnceCell::from(table), 1_usize.into(), mark);
    assert!(matches!(result, Err(OperatorFault::WrongBinding)));
    assert_eq!(refusing.1.load(Ordering::Relaxed), 1);
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert_eq!(buffers.store.pooled_tables(), 0);
    W::Session::from((policy, FrameLoan(&mut buffers))).release_temporaries(mark);
    assert_eq!(buffers.scratch.temporaries.len(), 0);
    assert_eq!(buffers.store.pooled_tables(), 1);
    W::Session::from((policy, FrameLoan(&mut buffers))).release_temporaries(mark);
    let trace = PORTS.take().expect("temporary base trace");
    assert_eq!(
        trace
            .iter()
            .filter(|event| matches!(event, PortCall::Release(_)))
            .count(),
        1
    );
    assert_eq!(buffers.store.pooled_tables(), 1);
}
