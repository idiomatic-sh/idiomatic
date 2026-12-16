//! Exercise the selected lattice in a partitioned kernel and inspect the emitted row.
use super::interface::WorklistKernelServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::operator_catalog::collections::operators::worklist::item_test::{declaration, schema};
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

fn check(kernel: &mut impl WorklistKernelServicePort, shapes: [&Shape; 3]) {
    let [roots, edges, bounds] = shapes;
    assert_eq!(
        kernel.write_worklist(&declaration(), roots, edges, bounds),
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
    let roots = schema(&[("root", number), ("state", number), ("root_key", number)]);
    let edges = schema(&[
        ("after", number),
        ("before", number),
        ("rank", number),
        ("target", number),
        ("source", number),
        ("edge_key", number),
    ]);
    let bounds = schema(&[("hi", number), ("lo", number)]);
    let input = TestTable::from_rows(&roots, &[&[10, 0, 7]]);
    let transitions = TestTable::from_rows(&edges, &[&[1, 0, 1, 20, 10, 7]]);
    let chain = TestTable::from_rows(&bounds, &[&[1, 0]]);
    let output = schema(&[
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
            worker.paired(&left, &right, [], &mut writer),
            lattice,
            &mut queue.walk,
        );
        check(&mut kernel, [&roots, &edges, &bounds]);
    }
    assert_eq!(
        writer.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 1]]
    );
    let mut alternate = store.write(&prepared, 1.into());
    check(
        &mut super::factory::new(
            worker.paired(&input.reader(), &transitions.reader(), [], &mut alternate),
            Alternate,
            &mut queue.walk,
        ),
        [&roots, &edges, &bounds],
    );
    assert_eq!(
        alternate.finish().rows_as_words(),
        vec![vec![7, 10, 10, 20, 1, 0, 81]]
    );
}
