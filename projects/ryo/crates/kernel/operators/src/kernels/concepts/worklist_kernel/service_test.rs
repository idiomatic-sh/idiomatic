//! Exercise the selected lattice in a partitioned kernel and inspect the emitted row.
use super::interface::WorklistKernelServicePort;
use super::interface::WorklistKernelSessionServicePort as _;
use crate::kernels::concepts::execution_policies::service_test as execution;
use crate::kernels::concepts::traversal_binding::types::QueueLoan;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::worklist::item_test;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::capture_dictionary;
use crate::operator_catalog::concepts::capture_walk;
use crate::operator_catalog::concepts::occurrence_sink;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort as _;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeSessionServicePort;
use crate::operator_catalog::concepts::worklist_lattice::schema::Lattice;
use crate::operator_catalog::concepts::worklist_lattice::schema::LatticeOrder;
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalSessionServicePort;
use crate::operator_catalog::concepts::worklist_traversal::schema::Scheduled;
use crate::operator_catalog::concepts::worklist_traversal::schema::Traversal;
use crate::operator_catalog::concepts::worklist_traversal::schema::{Emission, HeldState};
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::ScanRecorder;
use crate::run::types::NodeTable;
use crate::test_tables::{Store, TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::{Arc, Mutex};

fn check<'a, B, C, K>(worker: &'a B, loan: QueueLoan<'a, C, K>, shapes: [&Shape; 3])
where
    B: WorklistKernelServicePort,
    C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
    K: TableColumnsServicePort,
{
    let mut kernel = B::Session::from((worker.propagation_policy(), loan));
    let [roots, edges, bounds] = shapes;
    let missing = Shape::from(Vec::new());
    let args = item_test::declaration();
    // An invalid input position reaches the selected item observer before any policy runs.
    assert_eq!(
        kernel.run_worklist(
            &args,
            std::slice::from_ref(roots),
            [0.into(), 1.into(), 0.into()]
        ),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        kernel.write_worklist(&args, &missing, &missing, &missing),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: args.lower,
            shape: missing
        })))
    );
    assert_eq!(
        kernel.write_worklist(&item_test::declaration(), roots, edges, bounds),
        Ok(())
    );
}

/// A caller-supplied order maps the reached state to a different external spelling.
#[derive(Clone)]
struct Alternate;
impl WorklistLatticeServicePort for Alternate {
    type Policy = Self;
    fn lattice_policy(&self) -> &Self {
        self
    }
    type Session<'a, T: TableColumnsServicePort + 'a> = Self;
}
impl<'a, T: TableColumnsServicePort> From<(&'a Self, &'a T, &'a mut Lattice)> for Alternate {
    fn from((selected, _, _): (&'a Self, &'a T, &'a mut Lattice)) -> Self {
        selected.clone()
    }
}
impl WorklistLatticeSessionServicePort for Alternate {
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<LatticeOrder, OperatorFault> {
        assert_eq!([lower, upper], [1.into(), 0.into()]);
        Ok(LatticeOrder::Bottom(StateId(0)))
    }
    fn state_id(&self, word: CellWord) -> Result<StateId, OperatorFault> {
        match u64::from(word) {
            0 => Ok(StateId(0)),
            1 => Ok(StateId(1)),
            _ => Err(OperatorFault::NotALattice),
        }
    }
    fn state_word(&self, state: StateId) -> Result<CellWord, OperatorFault> {
        match state.0 {
            0 => Ok(0.into()),
            1 => Ok(81.into()),
            _ => Err(OperatorFault::NotALattice),
        }
    }
    fn join_states(&self, left: StateId, right: StateId) -> Result<StateId, OperatorFault> {
        Ok(StateId(left.0.max(right.0)))
    }
}

#[test]
fn schedules_increasing_states_and_emits_transition_row() {
    let number = CellKind::Number;
    let roots = item_test::schema(&[("root", number), ("state", number), ("root_key", number)]);
    let edges = item_test::schema(&[
        ("after", number),
        ("before", number),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let bounds = item_test::schema(&[("hi", number), ("lo", number)]);
    let input = TestTable::from_rows(&roots, &[&[10, 0, 7]]);
    let transitions = TestTable::from_rows(&edges, &[&[1, 0, 1, 20, 10, 7]]);
    let chain = TestTable::from_rows(&bounds, &[&[1, 0]]);
    let output = item_test::schema(&[
        ("k", number),
        ("root", number),
        ("from", number),
        ("to", number),
        ("rank", number),
        ("before", number),
        ("after", number),
    ]);
    let mut store = Store::<false>::default();
    let prepared = store.prepare(&output);
    let mut queue = WorkQueue::default();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mut writer = store.write(&prepared, 1.into());
    let reader = chain.reader();
    let left = input.reader();
    let right = transitions.reader();
    let [kernel, columns, lattice, frontier] = std::array::from_fn(|_| Recorder::default());
    check(
        &super::factory::new(
            kernel.clone(),
            crate::operator_catalog::concepts::worklist_columns::factory::new(columns.clone()),
            crate::operator_catalog::concepts::worklist_lattice::factory::new(lattice.clone()),
            crate::operator_catalog::concepts::worklist_traversal::factory::new(ScanRecorder {
                scope: "worklist",
                events: frontier.clone(),
            }),
        ),
        QueueLoan::from((
            pairs::open(&worker, &left, &right, [], &mut writer),
            &reader,
            &mut queue,
        )),
        [&roots, &edges, &bounds],
    );
    assert_eq!(
        writer.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 1]]
    );
    check_measurements(&kernel, columns, lattice, frontier);
    let mut alternate = store.write(&prepared, 1.into());
    let schedule = Arc::<Mutex<Vec<Scheduled>>>::default();
    check(
        &super::factory::new(
            Off,
            crate::operator_catalog::concepts::worklist_columns::factory::new(Off),
            Alternate,
            RecordingFrontier {
                inner: crate::operator_catalog::concepts::worklist_traversal::factory::new(Off),
                schedule: Arc::clone(&schedule),
            },
        ),
        QueueLoan::from((
            pairs::open(&worker, &left, &right, [], &mut alternate),
            &reader,
            &mut queue,
        )),
        [&roots, &edges, &bounds],
    );
    assert_eq!(
        *schedule.lock().unwrap(),
        [Scheduled::Root(0.into()), Scheduled::Target(0.into())]
    );
    assert_eq!(
        alternate.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 81]]
    );
}

#[derive(Clone)]
struct RecordingFrontier<B> {
    inner: B,
    schedule: Arc<Mutex<Vec<Scheduled>>>,
}
impl<B: WorklistTraversalServicePort> WorklistTraversalServicePort for RecordingFrontier<B> {
    type Policy = Self;
    fn traversal_policy(&self) -> &Self {
        self
    }
    type Session<'a>
        = RecordVisits<'a, B::Session<'a>>
    where
        Self: 'a;
}
impl<'a, B: WorklistTraversalServicePort> From<(&'a RecordingFrontier<B>, &'a mut Traversal)>
    for RecordVisits<'a, B::Session<'a>>
{
    fn from((selected, storage): (&'a RecordingFrontier<B>, &'a mut Traversal)) -> Self {
        Self {
            inner: B::Session::from((selected.inner.traversal_policy(), storage)),
            schedule: &selected.schedule,
        }
    }
}
/// Observe the actual discovery order through a caller-installed frontier.
struct RecordVisits<'a, T> {
    /// Worker-selected queue implementation.
    inner: T,
    /// Physical roots and targets taken from the queue.
    schedule: &'a Mutex<Vec<Scheduled>>,
}

impl<T: WorklistTraversalSessionServicePort> WorklistTraversalSessionServicePort
    for RecordVisits<'_, T>
{
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId) {
        self.inner.start(first, origin, state);
    }
    fn next(&mut self) -> Scheduled {
        let entry = self.inner.next();
        if entry != Scheduled::Complete {
            self.schedule.lock().unwrap().push(entry);
        }
        entry
    }
    fn state(&self, from: CellWord) -> HeldState {
        self.inner.state(from)
    }
    fn record_transition(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Emission {
        self.inner.record_transition(edge, to, bottom, reached)
    }
}

#[test]
fn empty_lattice_precedes_source_binding_and_the_item_records_early_returns() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let number = CellKind::Number;
    let root_shape =
        item_test::schema(&[("root", number), ("state", number), ("root_key", number)]);
    let edge_shape = item_test::schema(&[
        ("after", number),
        ("before", number),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let bounds = item_test::schema(&[("hi", number), ("lo", number)]);
    let root_table = TestTable::from_rows(&root_shape, &[&[10, 0, 7]]);
    let edges = TestTable::from_rows(&edge_shape, &[]);
    let empty = TestTable::from_rows(&bounds, &[]);
    let reader = empty.reader();
    let roots = root_table.reader();
    let transitions = edges.reader();
    let mut queue = WorkQueue::default();
    let mut output = TestWriter::new(&crate::test_dispatch::numeric_shape(7));
    let args = item_test::declaration();
    let missing = Shape::from(Vec::new());
    {
        let selected = crate::run_factory::worklist(kit.clone());
        let mut kernel = crate::test_kernels::open_worklist(
            &selected,
            QueueLoan::from((
                pairs::open(&worker, &roots, &transitions, [], &mut output),
                &reader,
                &mut queue,
            )),
        );
        assert_eq!(
            kernel.run_worklist(
                &args,
                &[edge_shape, root_shape, bounds.clone()],
                [1.into(), 0.into(), 2.into()]
            ),
            Err(OperatorFault::NotALattice)
        );
        assert_eq!(
            kernel.run_worklist(
                &args,
                &[missing.clone(), bounds],
                [0.into(), 0.into(), 1.into()]
            ),
            Err(OperatorFault::NotALattice)
        );
        assert_eq!(
            kernel.run_worklist(&args, std::slice::from_ref(&missing), [0.into(); 3]),
            Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: args.lower,
                shape: missing
            })))
        );
    }
    assert_eq!(output.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(queue.walk.root_keys, Vec::<ColumnNumber>::new());
    let snapshot = kit.snapshot().expect("all worklist spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::operator_catalog::collections::operators::worklist::item::run"]
            .calls,
        3
    );
    assert_eq!(
        points["ryo_operators::kernels::concepts::worklist_kernel::service::write_worklist"]
            .outcomes["Failed"],
        3
    );
    assert_eq!(points["ryo_operators::operator_catalog::concepts::worklist_lattice::service::read_lattice"].calls,2);
}

#[test]
fn worker_routes_the_entire_worklist_to_the_supplied_frontier() {
    let schedule = Arc::<Mutex<Vec<Scheduled>>>::default();
    let observed = RecordingFrontier {
        inner: crate::operator_catalog::concepts::worklist_traversal::factory::new(Off),
        schedule: Arc::clone(&schedule),
    };
    let selected = super::factory::new(
        Off,
        crate::operator_catalog::concepts::worklist_columns::factory::new(Off),
        crate::operator_catalog::concepts::worklist_lattice::factory::new(Off),
        observed,
    );
    let output = execution::with_worklist(
        OperatorName::Worklist,
        2,
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        crate::kernels::concepts::axis::factory::new(Off),
        crate::kernels::concepts::unary_binding::factory::new(
            Off,
            crate::kernel_fixture::symbols(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
            capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
            occurrence_sink::factory::new(Off),
        ),
        selected,
    )
    .unwrap();
    let NodeTable::Materialized(rows) = output else {
        panic!("two transitions must be published")
    };
    assert_eq!(
        rows.rows_as_words(),
        [vec![0, 0, 1, 0, 0, 0], vec![0, 0, 1, 1, 0, 0]]
    );
    assert_eq!(
        *schedule.lock().unwrap(),
        [Scheduled::Root(0.into()), Scheduled::Root(1.into())]
    );
}

/// Each selected policy records only its own work. The missing schema fails before validation.
fn check_measurements(kernel: &Recorder, columns: Recorder, lattice: Recorder, frontier: Recorder) {
    let kernel_snapshot = kernel.snapshot().expect("item and kernel spans closed");
    let kernel_points = &kernel_snapshot.threads[&std::thread::current().id()].points;
    let item = "ryo_operators::operator_catalog::collections::operators::worklist::item::run";
    let write = "ryo_operators::kernels::concepts::worklist_kernel::service::write_worklist";
    assert_eq!(kernel_points.len(), 2);
    assert_eq!(kernel_points[item].calls, 1);
    assert_eq!(kernel_points[write].calls, 2);
    assert_eq!(kernel_points[write].outcomes["Failed"], 1);
    for (observer, point, calls) in [
        (
            columns,
            "ryo_operators::operator_catalog::concepts::worklist_columns::service::bind_worklist",
            1,
        ),
        (
            lattice,
            "ryo_operators::operator_catalog::concepts::worklist_lattice::service::read_lattice",
            1,
        ),
        (
            frontier,
            "ryo_operators::operator_catalog::concepts::worklist_traversal::service::start",
            1,
        ),
    ] {
        let snapshot = observer.snapshot().expect("all worklist spans closed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points.len(), 1);
        assert_eq!(points[point].calls, calls);
    }
}
