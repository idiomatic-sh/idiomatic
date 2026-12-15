//! Unit tests for `worker_table` `TableService` constructors and metadata accessors.

use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowCount;
use std::rc::Rc;

#[test]
fn table_rows_and_shape_report_owned_metadata() {
    let shape = test_shape(&[("n", CellKind::Number)]);
    let pool = crate::tables::types_test::pool::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let tables = crate::tables::types_test::context(pool, room);
    let table = tables.wrap_owned(
        shape.clone(),
        RowCount::from(2),
        vec![vec![CellWord::from(1_u64), CellWord::from(2_u64)]],
    );
    assert_eq!(RowCount::from(&table), RowCount::from(2));
    assert_eq!(table.shape(), Some(&shape));
}

use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;

#[test]
fn worker_owns_each_backing_and_recycles_fill_buffers() {
    use crate::tables::{concepts, types_test};
    let probe = types_test::SpanProbe::default();
    let rooms = Rc::new(concepts::worker_room::factory::new(
        Rc::default(),
        probe.clone(),
    ));
    let indexes = Rc::new(types_test::indexes());
    let population =
        concepts::population::factory::new(Rc::clone(&rooms), Rc::clone(&indexes), probe.clone());
    let columns = concepts::worker_column::factory::new(probe.clone());
    let pool = types_test::pool::new(probe.clone());
    // Check that equality distinguishes fresh handles with identical initial state.
    assert_ne!(probe, types_test::SpanProbe::default());
    assert_ne!(pool, types_test::pool::new(probe.clone()));
    check(
        &Rc::new(super::factory::new(
            pool.clone(),
            Clone::clone(&probe),
            rooms,
            indexes,
            columns,
            population,
        )),
        &probe,
        &pool,
    );
}

use super::super::kept_indexes::{interface::KeptIndexesServicePort as _, types::KeptIndexes};
use super::super::population::interface::PopulationServicePort as _;
use super::super::worker_column::{interface::WorkerColumnServicePort as _, types::ColumnCache};
use super::super::worker_room::interface::WorkerRoomServicePort as _;
use super::types::{FilledInner, TableStorage};
use crate::tables::types_test::row_span;
use instrumentation::{Instruments as _, point_literal};
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::row_lookup::types::IndexKey;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_table::table::types::{MatchedRows, RowNumber};

fn check<P>(
    service: &Rc<
        impl super::interface::WorkerTableServicePort<
            Kit = crate::tables::types_test::SpanProbe,
            Pool = P,
        >,
    >,
    probe: &crate::tables::types_test::SpanProbe,
    selected: &P,
) where
    P: ColumnPoolServicePort + Eq + std::fmt::Debug,
{
    assert_eq!(service.pool(), selected);
    assert_eq!(service.instruments(), probe);
    let shape = test_shape(&[("n", CellKind::Number)]);
    assert_eq!(
        service.take_fill_columns(2.into()),
        vec![Vec::<CellWord>::new(), Vec::new()]
    );
    let vacant_columns = PoolColumns(Vec::new());
    assert_eq!(service.pool().list(1.into()), vacant_columns);
    let cells = vec![CellWord::from(11_u64); 17];
    let expected = cells.capacity();
    let allocation = cells.as_ptr();
    let returned = Some(row_span(
        point_literal(b"store.pool.give"),
        1,
        u64::try_from(expected).expect("small column capacity"),
    ));
    assert_ne!(probe.last(), returned);
    service.return_fill_columns(vec![cells]);
    assert_eq!(probe.last(), returned);
    verify_recycled(selected, allocation);
    let taken = Some(row_span(point_literal(b"store.pool.take"), 0, 1));
    assert_ne!(probe.last(), taken);
    let acquired = service.take_fill_columns(1.into());
    assert_eq!(probe.last(), taken);
    assert_eq!(acquired[0].capacity(), expected);
    assert_eq!(acquired[0].as_ptr(), allocation);
    let point = point_literal(b"store.table.owned");
    let measured = Some((point, Vec::new()));
    assert_ne!(probe.last(), measured);
    service.instruments().measure(point, || ());
    assert_eq!(probe.last(), measured);
    assert_eq!(service.rooms().intern_shape(&shape), shape);
    let kept = service.indexes().new_kept(1.into());
    assert_eq!(kept.slots.len(), 1);
    let keys = [5_u64, 7, 5].map(IndexKey::from);
    let index = service
        .indexes()
        .get_or_build(&kept, 0.into(), keys.into_iter())
        .expect("valid key column");
    let matching = MatchedRows(&[RowNumber::from(0), RowNumber::from(2)]);
    assert_eq!(service.indexes().rows_for(index, 5_u64.into()), matching);
    let cache = ColumnCache::from(Count::from(1));
    assert_eq!(
        service.columns().lent_cell(
            &cache,
            0.into(),
            0.into(),
            &[8_u64.into()],
            CellKind::Number,
            None
        ),
        CellWord::from(8_u64)
    );
    let filled = single_fill(&shape, cache, service.indexes().new_kept(1.into()));
    assert_eq!(
        RowCount::from(&service.wrap_filled(Rc::clone(&filled))),
        RowCount::from(1)
    );
    let validated = service.wrap_filled(Rc::clone(&filled));
    verify_shared_fill(&validated, &filled);
    assert_eq!(
        service
            .wrap_owned(shape.clone(), 1.into(), vec![vec![1_u64.into()]])
            .shape(),
        Some(&shape)
    );
    assert_eq!(
        RowCount::from(&service.wrap_owned_with_retained(
            shape.clone(),
            1.into(),
            vec![vec![6_u64.into()]],
            1.into()
        )),
        RowCount::from(1)
    );
    let retained_cells = vec![vec![6_u64.into()]];
    let retained =
        service.wrap_owned_with_retained(shape.clone(), 1.into(), retained_cells, 1.into());
    verify_retained(&retained);
    assert_eq!(
        RowCount::from(&service.wrap_owned(shape.clone(), 1.into(), vec![vec![2_u64.into()]])),
        RowCount::from(1)
    );
    let vacant = service
        .population()
        .assemble(&shape, &[])
        .expect("declared shape");
    let empty_offsets: &[RowNumber] = &[];
    assert_eq!(service.population().piece_offsets(&vacant), empty_offsets);
    let empty = service
        .population()
        .assemble(&shape, &[])
        .expect("empty population");
    assert_eq!(service.wrap_population(vacant).shape(), Some(&shape));
    assert_eq!(
        RowCount::from(&service.wrap_population(empty)),
        RowCount::from(0)
    );
}

fn verify_recycled(selected: &impl ColumnPoolServicePort, allocation: *const CellWord) {
    let mut recycled = selected.list(1.into());
    selected.take(0.into(), 1.into(), &mut recycled);
    assert_eq!(recycled, PoolColumns(vec![Vec::new()]));
    assert_eq!(recycled.0[0].as_ptr(), allocation);
    selected.give(recycled);
}

fn single_fill(shape: &Shape, cache: ColumnCache, indexes: KeptIndexes) -> Rc<FilledInner> {
    Rc::new(FilledInner {
        shape: shape.clone(),
        rows: 1.into(),
        columns: vec![vec![8_u64.into()]],
        word_map: std::cell::OnceCell::new(),
        cache,
        indexes,
    })
}

fn verify_retained<C>(retained: &super::interface::WorkerTable<C>)
where
    C: super::interface::WorkerTableServicePort,
{
    let TableStorage::Owned(owned) = &retained.inner.as_ref().expect("owned table").storage else {
        panic!("owned storage")
    };
    assert_eq!(owned.retained_cells, Count::from(1));
    assert_eq!(owned.columns, vec![vec![CellWord::from(6_u64)]]);
}

fn verify_shared_fill<C>(validated: &super::interface::WorkerTable<C>, filled: &Rc<FilledInner>)
where
    C: super::interface::WorkerTableServicePort,
{
    let TableStorage::Filled(stored) = &validated.inner.as_ref().expect("validated table").storage
    else {
        panic!("fill storage")
    };
    assert!(Rc::ptr_eq(stored, filled));
}
