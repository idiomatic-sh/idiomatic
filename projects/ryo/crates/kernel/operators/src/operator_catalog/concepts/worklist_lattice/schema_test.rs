//! Verify finite worklist lattice validation and least-upper-bound queries.
use super::schema::Lattice;
use crate::operator_catalog::collections::operators::worklist::item::{
    bottom, join_states, read_lattice, state_id, state_word,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::TestTable;
use ryo_table::{CellKind, Shape, ShapeColumn};

#[test]
fn validates_chain_lattice_and_rejects_cycles() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("lo").into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: String::from("hi").into(),
            kind: CellKind::Number,
        },
    ]);
    let chain = TestTable::from_rows(&shape, &[&[0, 1], &[1, 2]]);
    let chain_reader = chain.reader();
    let mut scratch = Lattice::default();
    let order = read_lattice(&mut scratch, &chain_reader, 0.into(), 1.into())
        .expect("valid chain")
        .expect("nonempty lattice");
    let low = bottom(&order);
    let mid = state_id(&order, 1.into()).expect("mid state");
    let top = state_id(&order, 2.into()).expect("top state");
    assert_eq!(state_word(&order, low).expect("bottom word"), 0.into());
    assert_eq!(join_states(&order, low, mid).expect("join"), mid);
    assert_eq!(join_states(&order, mid, top).expect("join"), top);

    let cycle = TestTable::from_rows(&shape, &[&[0, 1], &[1, 0]]);
    let cycle_reader = cycle.reader();
    assert!(matches!(
        read_lattice(&mut scratch, &cycle_reader, 0.into(), 1.into()),
        Err(OperatorFault::NotALattice)
    ));
}
