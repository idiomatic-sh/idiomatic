//! Independent state and join expectations over authored bounds.
use super::interface::WorklistLatticeServicePort;
use super::schema::{Lattice, StateId};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;

fn check(order: &mut impl WorklistLatticeServicePort) {
    let low = order
        .read_lattice(0.into(), 1.into())
        .expect("chain")
        .expect("nonempty");
    assert_eq!(low, StateId(0));
    let mid = order.state_id(1.into()).expect("mid state");
    let top = order.state_id(2.into()).expect("top state");
    assert_eq!(mid, StateId(1));
    assert_eq!(top, StateId(2));
    assert_eq!(order.state_word(low), Ok(0.into()));
    assert_eq!(order.state_word(top), Ok(2.into()));
    assert_eq!(order.join_states(low, mid), Ok(mid));
    assert_eq!(order.join_states(mid, top), Ok(top));
    assert_eq!(order.join_states(top, mid), Ok(top));
    assert_eq!(
        order.join_states(low, StateId(3)),
        Err(OperatorFault::NotALattice)
    );
    assert_eq!(order.state_id(8.into()), Err(OperatorFault::NotALattice));
    assert_eq!(
        order.read_lattice(0.into(), 2.into()),
        Err(OperatorFault::NotALattice)
    );
    assert_eq!(order.state_word(top), Err(OperatorFault::NotALattice));
    assert_eq!(order.join_states(mid, top), Err(OperatorFault::NotALattice));
    assert_eq!(order.state_id(1.into()), Err(OperatorFault::NotALattice));
}

#[test]
fn validates_chain_lattice_and_rejects_cycles() {
    let shape = test_dispatch::numeric_shape(3);
    let chain = TestTable::from_rows(&shape, &[&[0, 1, 1], &[1, 2, 0]]);
    let mut index = Lattice::default();
    let reader = chain.reader();
    let mut order = super::factory::new(&Off, &reader, &mut index);
    check(&mut order);
}
