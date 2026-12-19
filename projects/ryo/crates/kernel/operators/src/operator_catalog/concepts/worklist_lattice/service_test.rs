//! Independent state and join expectations over authored bounds.
use super::interface::WorklistLatticeServicePort;
use super::interface::WorklistLatticeSessionServicePort;
use super::schema::LatticeOrder;
use super::schema::{Lattice, StateId};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::recording::Recorder;
use ryo_table::table_columns::interface::TableColumnsServicePort;

fn check<B>(worker: &B, reader: &impl TableColumnsServicePort, index: &mut Lattice)
where
    B: WorklistLatticeServicePort<Policy = ScanRecorder>,
{
    assert_eq!(worker.lattice_policy().scope, "lattice");
    let mut order = B::Session::from((worker.lattice_policy(), reader, index));
    check_order(&mut order);
}

fn check_order(order: &mut impl WorklistLatticeSessionServicePort) {
    // Ordinals follow sorted words, independently of the order of the chain.
    let low = StateId(2);
    let mid = StateId(0);
    let top = StateId(1);
    assert_eq!(order.state_id(90.into()), Err(OperatorFault::NotALattice));
    assert_eq!(order.state_word(low), Err(OperatorFault::NotALattice));
    assert_eq!(order.join_states(low, top), Err(OperatorFault::NotALattice));
    assert_eq!(
        order.read_lattice(0.into(), 1.into()),
        Ok(LatticeOrder::Bottom(low))
    );
    // Bad words, states and joins must leave the validated relation intact.
    assert_eq!(order.state_id(90.into()), Ok(low));
    assert_eq!(order.state_id(8.into()), Err(OperatorFault::NotALattice));
    assert_eq!(order.state_id(90.into()), Ok(low));
    assert_eq!(order.state_id(10.into()), Ok(mid));
    assert_eq!(order.state_id(30.into()), Ok(top));
    assert_eq!(order.state_word(low), Ok(90.into()));
    assert_eq!(
        order.state_word(StateId(3)),
        Err(OperatorFault::NotALattice)
    );
    assert_eq!(order.state_word(low), Ok(90.into()));
    assert_eq!(order.state_word(mid), Ok(10.into()));
    assert_eq!(order.state_word(top), Ok(30.into()));
    assert_eq!(order.join_states(mid, mid), Ok(mid));
    assert_eq!(order.join_states(low, mid), Ok(mid));
    assert_eq!(order.join_states(mid, top), Ok(top));
    assert_eq!(order.join_states(top, mid), Ok(top));
    assert_eq!(order.join_states(low, top), Ok(top));
    assert_eq!(
        order.join_states(low, StateId(3)),
        Err(OperatorFault::NotALattice)
    );
    assert_eq!(order.join_states(low, top), Ok(top));
    check_recovery(order);
}

fn check_recovery(order: &mut impl WorklistLatticeSessionServicePort) {
    let low = StateId(2);
    let mid = StateId(0);
    let top = StateId(1);
    assert_eq!(
        order.read_lattice(0.into(), 2.into()),
        Err(OperatorFault::NotALattice)
    );
    assert_eq!(order.state_word(top), Err(OperatorFault::NotALattice));
    assert_eq!(order.join_states(mid, top), Err(OperatorFault::NotALattice));
    assert_eq!(order.state_id(10.into()), Err(OperatorFault::NotALattice));

    // Re-reading the valid columns must rebuild the order after a cycle.
    assert_eq!(
        order.read_lattice(0.into(), 1.into()),
        Ok(LatticeOrder::Bottom(low))
    );
    assert_eq!(order.state_id(90.into()), Ok(low));
    assert_eq!(order.state_word(top), Ok(30.into()));
    assert_eq!(order.join_states(top, low), Ok(top));
}

#[test]
fn validates_chain_lattice_and_rejects_cycles() {
    let shape = test_dispatch::numeric_shape(3);
    let chain = TestTable::from_rows(&shape, &[&[90, 10, 10], &[10, 30, 90]]);
    let mut index = Lattice::default();
    let reader = chain.reader();
    let events = Recorder::default();
    check(
        &super::factory::new(ScanRecorder {
            scope: "lattice",
            events: events.clone(),
        }),
        &reader,
        &mut index,
    );
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::worklist_lattice::service::read_lattice",
            3
        )
    );
}
