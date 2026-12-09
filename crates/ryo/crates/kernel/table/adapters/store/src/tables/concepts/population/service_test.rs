//! Behavioral proofs of `population::service` assembly, routing, equality, and materialization.

use super::service::{PopulationService, reach, same_population};
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::packed_table::types::{HomeFile, PackedTable};
use crate::tables::concepts::packed_words::types::Words;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, KeyReach, PopulationEquality, RowCount, RowNumber,
};
use std::rc::Rc;
use std::sync::Arc;

#[test]
fn assemble_routes_local_file_pieces_and_compares_equality() {
    let room = Rc::new(WorkerRoom::default());
    let service = PopulationService::new(
        RoomService::new(Rc::clone(&room), Off),
        IndexService::new(room, Off),
    );
    let decl = test_shape(&[("file", CellKind::File)]);
    let p1 = PackedTable::from_parts(
        decl.clone(),
        RowCount::from(2),
        HomeFile(1),
        Arc::from([Arc::new(Words::Constant(CellWord::from(1_u64)))]),
    );
    let p2 = PackedTable::from_parts(
        decl.clone(),
        RowCount::from(1),
        HomeFile(2),
        Arc::from([Arc::new(Words::Constant(CellWord::from(2_u64)))]),
    );
    let pop = match service.assemble(&decl, &[&p1, &p2]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("assemble failed: {error:?}"),
    };
    assert_eq!(pop.rows, RowCount::from(3));
    assert_eq!(reach(&pop, ColumnNumber::from(0_u32)), KeyReach::FilePieces);
    let mut rows = Vec::new();
    service.matching_rows(
        &pop,
        ColumnNumber::from(0_u32),
        CellWord::from(2_u64),
        &mut rows,
    );
    assert_eq!(rows, vec![RowNumber::from(2_u32)]);
    let full = service.materialize(&pop);
    assert_eq!(full.rows, RowCount::from(3));
    let pop2 = match service.assemble(&decl, &[&p1, &p2]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("assemble 2 failed: {error:?}"),
    };
    assert_eq!(same_population(&pop, &pop2), PopulationEquality::Same);

    // Two empty populations with different prepared shapes compare as Same.
    let other_decl = test_shape(&[("other", CellKind::Number)]);
    let empty_a = match service.assemble(&decl, &[]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("empty_a failed: {error:?}"),
    };
    let empty_b = match service.assemble(&other_decl, &[]) {
        Ok(assembled) => assembled,
        Err(error) => panic!("empty_b failed: {error:?}"),
    };
    assert_eq!(
        same_population(&empty_a, &empty_b),
        PopulationEquality::Same
    );
}
