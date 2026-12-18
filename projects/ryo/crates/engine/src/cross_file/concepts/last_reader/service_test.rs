//! Unit tests proving carried tables live until their last reader and release immediately after.
use super::interface::{HandoverRetentionServicePort as _, LastReaderServicePort};
use super::types::{ReaderItem, ReaderTracker, RepeatEligibility, RetainedSlot};
use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey, JoinedHandovers};
use crate::cross_file::types::OwnedCutFrontier;
use crate::scan::types::BindingPlace;
use crate::scan::types::{CarriedBlock, CarriedInput};
use std::sync::{Arc, Barrier};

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
fn check<R>(svc: &R)
where
    R: LastReaderServicePort,
{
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
    let retention = R::Retention::<'_, TestStore>::from((
        svc,
        tracker,
        std::mem::take(&mut joined.blocks),
        std::mem::take(&mut joined.frontiers),
    ));

    // After first reader finishes: f1/blk1 released immediately, f0/blk0 stays alive for second reader!
    retention.release_after_reader(Count::from(0_usize));
    // Repeated release for the same reader is idempotent and does not double-decrement key0.
    retention.release_after_reader(Count::from(0_usize));
    assert!(matches!(retention.block(key0), RetainedSlot::Live(_)));
    assert!(matches!(retention.block(key1), RetainedSlot::Released));

    // After second reader finishes: f0/blk0 released immediately!
    retention.release_after_reader(Count::from(1_usize));
    assert!(matches!(retention.block(key0), RetainedSlot::Released));
    assert!(matches!(retention.block(key1), RetainedSlot::Released));
    assert!(matches!(
        retention.frontier(FrontierSlotKey {
            file: f0,
            binding: b0,
            request: req0,
        }),
        RetainedSlot::Released
    ));

    verify_orphan_release(svc, key1);
}

fn verify_orphan_release<R>(svc: &R, key1: BlockKey)
where
    R: LastReaderServicePort,
{
    // Final cleanup must free blocks with no scheduled reader, even after a partial run.
    let mut orphan_blocks = FxHashMap::default();
    let _prev = orphan_blocks.insert(key1, Arc::new(dummy_packed()));
    let orphan_retention = R::Retention::<'_, TestStore>::from((
        svc,
        ReaderTracker::default(),
        orphan_blocks,
        FxHashMap::default(),
    ));
    assert!(matches!(
        orphan_retention.block(key1),
        RetainedSlot::Live(_)
    ));
    orphan_retention.release_all();
    assert!(matches!(
        orphan_retention.block(key1),
        RetainedSlot::Released
    ));
    // Releasing all when empty is a clean no-op.
    orphan_retention.release_all();
    assert!(matches!(
        orphan_retention.block(key1),
        RetainedSlot::Released
    ));
}

#[test]
fn concurrent_multi_reader_release_keeps_shared_entries_until_last_thread_finishes() {
    let service = super::factory::new(Off);
    check_concurrent_multi_reader(&service);
}

fn seed_concurrent_handovers(
    file0: FileId,
    binding: BindingPlace,
) -> (
    JoinedHandovers<TestStore>,
    BlockKey,
    Vec<BlockKey>,
    Vec<RequestPlace>,
) {
    let mut joined = empty_joined();
    let blk_shared = CarriedBlock::from(0_u32);
    let key_shared = BlockKey {
        file: file0,
        block: blk_shared,
    };
    joined.extend([(key_shared, dummy_packed())]);
    let mut private_keys = Vec::new();
    let mut requests = Vec::new();
    for idx in 0_u32..4_u32 {
        let req = RequestPlace::from(idx);
        let blk_priv = CarriedBlock::from(idx + 1_u32);
        let key_priv = BlockKey {
            file: file0,
            block: blk_priv,
        };
        joined.extend([(key_priv, dummy_packed())]);
        joined.extend([(
            FrontierSlotKey {
                file: file0,
                binding,
                request: req,
            },
            Arc::new(OwnedCutFrontier::Rows {
                inputs: Box::from([
                    CarriedInput::Block(blk_shared),
                    CarriedInput::Block(blk_priv),
                ]),
                partial: Box::new([]),
            }),
        )]);
        private_keys.push(key_priv);
        requests.push(req);
    }
    (joined, key_shared, private_keys, requests)
}

fn check_concurrent_multi_reader<R>(svc: &R)
where
    R: LastReaderServicePort,
{
    let binding = BindingPlace(Count::from(0_usize));
    let inv = [FilePath::from("shared.txt".to_owned())];
    let file0 = FileId::from(0_u32);
    let (mut joined, key_shared, private_keys, requests) =
        seed_concurrent_handovers(file0, binding);
    let frontier_files = [file0];
    let items: Vec<ReaderItem<'_>> = requests
        .iter()
        .map(|&request| ReaderItem {
            binding,
            request,
            inventory: &inv,
            files: &inv,
            frontier_files: &frontier_files,
        })
        .collect();

    let tracker = svc.count_readers(&items, &joined);
    assert_eq!(tracker.live_block_count(), Count::from(5_usize));

    let retention = R::Retention::<'_, TestStore>::from((
        svc,
        tracker,
        std::mem::take(&mut joined.blocks),
        std::mem::take(&mut joined.frontiers),
    ));

    // Release readers 0, 1, and 2 concurrently (including duplicate calls on reader 0).
    let barrier = Barrier::new(3_usize);
    std::thread::scope(|scope| {
        for idx in 0_usize..3_usize {
            let retention_ref = &retention;
            let barrier_ref = &barrier;
            let _handle = scope.spawn(move || {
                let _wait = barrier_ref.wait();
                retention_ref.release_after_reader(Count::from(idx));
                if idx == 0_usize {
                    retention_ref.release_after_reader(Count::from(idx));
                }
            });
        }
    });

    for &priv_key in private_keys.iter().take(3_usize) {
        assert!(matches!(retention.block(priv_key), RetainedSlot::Released));
    }
    assert!(matches!(
        retention.block(private_keys[3]),
        RetainedSlot::Live(_)
    ));
    assert!(
        matches!(retention.block(key_shared), RetainedSlot::Live(_)),
        "shared block must stay live until the 4th reader completes"
    );

    // Final reader finishes concurrently across duplicate release attempts -> everything releases cleanly.
    let tail_barrier = Barrier::new(2_usize);
    std::thread::scope(|scope| {
        for _ in 0_usize..2_usize {
            let retention_ref = &retention;
            let barrier_ref = &tail_barrier;
            let _handle = scope.spawn(move || {
                let _wait = barrier_ref.wait();
                retention_ref.release_after_reader(Count::from(3_usize));
            });
        }
    });
    assert!(matches!(
        retention.block(key_shared),
        RetainedSlot::Released
    ));
    assert!(matches!(
        retention.block(private_keys[3]),
        RetainedSlot::Released
    ));
    for req in requests {
        assert!(matches!(
            retention.frontier(FrontierSlotKey {
                file: file0,
                binding,
                request: req,
            }),
            RetainedSlot::Released
        ));
    }
}
fn empty_joined() -> JoinedHandovers<TestStore> {
    JoinedHandovers::<TestStore> {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}
