//! Exercise the selected lattice in a partitioned kernel and inspect the emitted row.
use super::interface::WorklistKernelServicePort;
use crate::operator_catalog::collections::operators::worklist::item_test;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::columns::service_test as pairs;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort as _;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use crate::operator_catalog::concepts::worklist_traversal::schema::Scheduled;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::test_tables::{Store, TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

fn check<'scan>(kernel: &mut impl WorklistKernelServicePort<'scan>, shapes: [&Shape; 3]) {
    let [roots, edges, bounds] = shapes;
    let missing = Shape::from(Vec::new());
    let args = item_test::declaration();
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
struct Alternate;
impl WorklistLatticeServicePort for Alternate {
    fn read_lattice(
        &mut self,
        lower: ColumnNumber,
        upper: ColumnNumber,
    ) -> Result<Option<StateId>, OperatorFault> {
        assert_eq!([lower, upper], [1.into(), 0.into()]);
        Ok(Some(StateId(0)))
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
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let mut writer = store.write(&prepared, 1.into());
    {
        let reader = chain.reader();
        let lattice = crate::operator_catalog::concepts::worklist_lattice::factory::new(
            &Off,
            &reader,
            &mut queue.lattice,
        );
        let left = input.reader();
        let right = transitions.reader();
        let mut kernel = super::factory::new(
            crate::operator_catalog::concepts::worklist_columns::factory::new(pairs::open(
                &worker,
                &left,
                &right,
                [],
                &mut writer,
            )),
            lattice,
            crate::operator_catalog::concepts::worklist_traversal::factory::new(
                &Off,
                &mut queue.traversal,
            ),
            &mut queue.walk,
        );
        check(&mut kernel, [&roots, &edges, &bounds]);
    }
    assert_eq!(
        writer.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 1]]
    );
    let mut alternate = store.write(&prepared, 1.into());
    let mut schedule = Vec::new();
    check(
        &mut super::factory::new(
            crate::operator_catalog::concepts::worklist_columns::factory::new(pairs::open(
                &worker,
                &input.reader(),
                &transitions.reader(),
                [],
                &mut alternate,
            )),
            Alternate,
            RecordVisits {
                inner: crate::operator_catalog::concepts::worklist_traversal::factory::new(
                    &Off,
                    &mut queue.traversal,
                ),
                schedule: &mut schedule,
            },
            &mut queue.walk,
        ),
        [&roots, &edges, &bounds],
    );
    assert_eq!(
        schedule,
        [Scheduled::Root(0.into()), Scheduled::Target(0.into())]
    );
    assert_eq!(
        alternate.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 81]]
    );
}

/// Observe the actual discovery order through a caller-installed frontier.
struct RecordVisits<'a, T> {
    /// Worker-selected queue implementation.
    inner: T,
    /// Physical roots and targets taken from the queue.
    schedule: &'a mut Vec<Scheduled>,
}

impl<T: WorklistTraversalServicePort> WorklistTraversalServicePort for RecordVisits<'_, T> {
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId) {
        self.inner.start(first, origin, state);
    }
    fn next(&mut self) -> Option<Scheduled> {
        self.inner
            .next()
            .inspect(|entry| self.schedule.push(*entry))
    }
    fn state(&self, from: CellWord) -> Option<StateId> {
        self.inner.state(from)
    }
    fn reach(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Option<StateId> {
        self.inner.reach(edge, to, bottom, reached)
    }
}

#[test]
fn empty_lattice_precedes_source_binding_and_the_item_records_early_returns() {
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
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
        let lattice = crate::operator_catalog::concepts::worklist_lattice::factory::new(
            &kit,
            &reader,
            &mut queue.lattice,
        );
        let frontier = crate::operator_catalog::concepts::worklist_traversal::factory::new(
            &kit,
            &mut queue.traversal,
        );
        let mut kernel = super::factory::new(
            crate::operator_catalog::concepts::worklist_columns::factory::new(pairs::open(
                &worker,
                &roots,
                &transitions,
                [],
                &mut output,
            )),
            lattice,
            frontier,
            &mut queue.walk,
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
