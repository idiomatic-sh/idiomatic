//! Unit tests proving carried tables live until their last reader and release immediately after.
use super::interface::LastReaderServicePort;
use super::types::{ReaderItem, RepeatEligibility};
use crate::cross_file::concepts::joined::types::{
    BlockKey, BlockPresence, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::types::BindingPlace;
use std::sync::Arc;

use crate::scan::service_test::fake_store::Store;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, PackedColumn, RowCount, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::RwLock;

type TestStore = Store;

fn dummy_packed() -> <TestStore as PackTablesServicePort>::Packed {
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = store.prepare(&shape);
    let mut writer = store.write(&prep, RowCount::from(1_usize));
    writer.row(&[CellWord::from(0_u64)]);
    let table = writer.finish();
    store
        .pack(&table, CellWord::from(0_u64), [PackedColumn::Original])
        .expect("pack")
}

#[test]
fn a_shared_frontier_lives_until_its_last_closed_reader() {
    let service = super::factory::new(Off);
    check(&service);
}
fn check(svc: &impl LastReaderServicePort) {
    let mut joined = empty_joined();
    let b0 = BindingPlace(Count::from(0_usize));
    let req0 = RequestPlace::from(0_u32);
    let req1 = RequestPlace::from(1_u32);
    let f0 = FileId::from(0_u32);
    let f1 = FileId::from(1_u32);
    let blk0 = CarriedBlock::from(0_u32);
    let blk1 = CarriedBlock::from(1_u32);

    let key0 = BlockKey {
        file: f0,
        block: blk0,
    };
    let key1 = BlockKey {
        file: f1,
        block: blk1,
    };
    joined.extend([(key0, dummy_packed())]);
    joined.extend([(key1, dummy_packed())]);
    joined.extend([(
        FrontierSlotKey {
            file: f0,
            binding: b0,
            request: req0,
        },
        Arc::new(OwnedCutFrontier::Rows {
            inputs: Box::from([CarriedInput::Block(blk0)]),
            partial: Box::new([]),
        }),
    )]);
    joined.extend([(
        FrontierSlotKey {
            file: f1,
            binding: b0,
            request: req0,
        },
        Arc::new(OwnedCutFrontier::Rows {
            inputs: Box::from([CarriedInput::Block(blk1)]),
            partial: Box::new([]),
        }),
    )]);
    joined.extend([(
        FrontierSlotKey {
            file: f0,
            binding: b0,
            request: req1,
        },
        Arc::new(OwnedCutFrontier::Rows {
            inputs: Box::from([CarriedInput::Block(blk0)]),
            partial: Box::new([]),
        }),
    )]);

    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let items = [
        ReaderItem {
            binding: b0,
            request: req0,
            inventory: &inv,
            files: &inv,
            frontier_files: &[f0, f1],
        },
        ReaderItem {
            binding: b0,
            request: req1,
            inventory: &inv,
            files: &inv,
            frontier_files: &[f0],
        },
    ];

    let tracker = svc.count_readers(&items, &joined);
    assert_eq!(tracker.live_block_count(), Count::from(2_usize));
    assert_eq!(
        RepeatEligibility::from((&tracker, tracker.scopes[0])),
        RepeatEligibility::Repeated
    );

    // After first reader finishes: f1/blk1 released immediately, f0/blk0 stays alive for second reader!
    svc.release_after_reader(&tracker, Count::from(0_usize), &joined);
    // Repeated release for the same reader is idempotent and does not double-decrement key0.
    svc.release_after_reader(&tracker, Count::from(0_usize), &joined);
    assert_eq!(joined.contains_block(key0), BlockPresence::Present);
    assert_eq!(joined.contains_block(key1), BlockPresence::Absent);
    assert_eq!(tracker.live_block_count(), Count::from(1_usize));

    // After second reader finishes: f0/blk0 released immediately!
    svc.release_after_reader(&tracker, Count::from(1_usize), &joined);
    assert_eq!(joined.live_block_count(), Count::from(0_usize));
    assert_eq!(joined.live_frontier_count(), Count::from(0_usize));
    assert_eq!(tracker.live_block_count(), Count::from(0_usize));

    // Final cleanup must free blocks with no scheduled reader, even after a partial run.
    joined.extend([(key1, dummy_packed())]);
    assert_eq!(joined.live_block_count(), Count::from(1_usize));
    svc.release_all(&tracker, &joined);
    assert_eq!(joined.live_block_count(), Count::from(0_usize));
    // Releasing all when empty is a clean no-op.
    svc.release_all(&tracker, &joined);
    assert_eq!(joined.live_block_count(), Count::from(0_usize));
}
fn empty_joined() -> JoinedHandovers<TestStore> {
    JoinedHandovers::<TestStore> {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}
