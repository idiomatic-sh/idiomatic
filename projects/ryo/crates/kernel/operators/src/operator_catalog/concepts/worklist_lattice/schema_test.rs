//! Verify that the index retains only source positions, even for repeated bounds.
use super::interface::WorklistLatticeServicePort;
use super::interface::WorklistLatticeSessionServicePort as _;
use super::schema::LatticeOrder;
use super::schema::{BoundRow, Lattice};
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::table_columns::interface::TableColumnsServicePort;

#[test]
fn compact_state_index_retains_source_positions() {
    let shape = test_dispatch::numeric_shape(2);
    let input = TestTable::from_rows(&shape, &[&[7, 9], &[9, 11]]);
    let mut index = Lattice::default();
    let worker = super::factory::new(Off);
    let LatticeOrder::Bottom(bottom) = open(&worker, &input.reader(), &mut index)
        .read_lattice(0.into(), 1.into())
        .expect("chain")
    else {
        panic!("expected the least state")
    };
    assert_eq!(bottom.0, 0);
    assert!(
        matches!(index.states.as_slice(),[BoundRow::Lower(first),_,BoundRow::Upper(last)] if u32::from(*first)==0 && u32::from(*last)==1)
    );
    assert_eq!(index.joins.len(), 9);
}

fn open<'a, B, T>(worker: &'a B, reader: &'a T, index: &'a mut Lattice) -> B::Session<'a, T>
where
    B: WorklistLatticeServicePort,
    T: TableColumnsServicePort,
{
    B::Session::from((worker.lattice_policy(), reader, index))
}
