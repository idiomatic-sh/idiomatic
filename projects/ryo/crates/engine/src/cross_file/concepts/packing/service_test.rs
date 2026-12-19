//! Retention, translation and failure ordering of packed blocks.
use super::interface::{CarryNumbersServicePort, PackServicePort as _, PackingServicePort};
use super::types::CarryBlock;
use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
type TestStore = Store;
struct MapNumbers {
    files: Vec<(u64, u64)>,
    words: Vec<(u64, u64)>,
    fail_word: Option<TableError>,
}

impl CarryNumbersServicePort for MapNumbers {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        self.files
            .iter()
            .find(|(src, _)| *src == u64::from(file))
            .map(|(_, dst)| CellWord::from(*dst))
            .ok_or(TableError::UnboundFile { file })
    }

    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        if let Some(err) = &self.fail_word {
            return Err(err.clone());
        }
        self.words
            .iter()
            .find(|(src, _)| *src == u64::from(word))
            .map(|(_, dst)| CellWord::from(*dst))
            .ok_or(TableError::UnboundWord { word })
    }
}

fn sample_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("sym".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("num".to_owned()),
            kind: CellKind::Number,
        },
    ])
}

#[test]
fn worker_translates_only_the_retained_cells_and_validates_empty_home() {
    check(&super::factory::new(Off));
}
fn check<P>(policy: &P)
where
    P: PackingServicePort,
{
    let worker_store: TestStore = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let mut worker = crate::scan::service_test::worker(worker_store);
    let mut store = worker.writes();
    let prepared = store.prepare(&sample_shape());

    // Empty table still validates home.
    let empty_table = store.write(&prepared, RowCount::from(0_usize)).finish();
    let mut missing_home = MapNumbers {
        files: Vec::new(),
        words: Vec::new(),
        fail_word: None,
    };
    let err = P::Session::from((policy, store.reborrow(), &mut missing_home))
        .pack(&empty_table, CellWord::from(9_u64), &[])
        .err();
    assert_eq!(
        err,
        Some(TableError::UnboundFile {
            file: CellWord::from(9_u64)
        })
    );

    let mut overflow = MapNumbers {
        files: vec![(9, 1_u64 << 32_u32)],
        words: Vec::new(),
        fail_word: None,
    };
    assert_eq!(
        P::Session::from((policy, store.reborrow(), &mut overflow))
            .pack(&empty_table, CellWord::from(9_u64), &[])
            .err(),
        Some(TableError::UnboundFile {
            file: CellWord::from(9_u64)
        })
    );

    // Non-empty table translates retained columns and replaces omitted columns with NULL.
    let mut writer = store.write(&prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from(2_u64),
        CellWord::from(7_u64),
        CellWord::from(3_u64),
        CellWord::from(99_u64),
    ]);
    let table = writer.finish();

    let mut nums = MapNumbers {
        files: vec![(2, 11)],
        words: vec![(3, 44)],
        fail_word: None,
    };
    let retained = [
        ColumnNumber::from(0_u32),
        ColumnNumber::from(1_u32),
        ColumnNumber::from(2_u32),
        ColumnNumber::from(2_u32),  // duplicate ignored
        ColumnNumber::from(99_u32), // out of range ignored
    ];
    let packed = P::Session::from((policy, store.reborrow(), &mut nums))
        .pack(&table, CellWord::from(2_u64), &retained)
        .expect("pack succeeds");
    assert_eq!(
        packed.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
        CellWord::from(11_u64)
    );
    assert_eq!(
        packed.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32)),
        CellWord::from((11_u64 << 32_u32) | 7_u64)
    );
    assert_eq!(
        packed.cell(RowNumber::from(0_u32), ColumnNumber::from(2_u32)),
        CellWord::from(44_u64)
    );
    assert_eq!(
        packed.cell(RowNumber::from(0_u32), ColumnNumber::from(3_u32)),
        CellWord::from(u64::MAX)
    );
}

#[test]
fn a_source_publishes_each_block_before_polling_the_next_and_stops_on_refusal() {
    let selected = super::factory::new(Off);
    check_polling(&selected);
}
fn check_polling<P>(policy: &P)
where
    P: PackingServicePort,
{
    let worker_store: TestStore = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let mut worker = crate::scan::service_test::worker(worker_store);
    let mut store = worker.writes();
    let prepared = store.prepare(&sample_shape());
    let mut w1 = store.write(&prepared, RowCount::from(1_usize));
    w1.row(&[
        CellWord::from(0_u64),
        CellWord::from(1_u64),
        CellWord::from(1_u64),
        CellWord::from(5_u64),
    ]);
    let good = w1.finish();

    let mut w2 = store.write(&prepared, RowCount::from(1_usize));
    w2.row(&[
        CellWord::from(0_u64),
        CellWord::from(1_u64),
        CellWord::from(999_u64), // unbound word triggers error
        CellWord::from(6_u64),
    ]);
    let bad = w2.finish();

    let retained = [ColumnNumber::from(2_u32)];
    let mut polled = 0_usize;
    let items = [(0_u32, &good), (1_u32, &bad), (2_u32, &good)];
    let stream = items.into_iter().map(|(block, table)| {
        polled += 1_usize;
        CarryBlock {
            block,
            table,
            retained: &retained[..],
        }
    });

    let mut nums = MapNumbers {
        files: vec![(0, 0)],
        words: vec![(1, 10)],
        fail_word: None,
    };
    let mut published = Vec::new();
    let result = {
        let mut session = P::Session::from((policy, store.reborrow(), &mut nums));
        let mut blocks = session.carry(CellWord::from(0_u64), stream);
        let result = blocks
            .by_ref()
            .try_for_each(|result| result.map(|item| published.push(item.block)));
        assert!(
            blocks.next().is_none(),
            "refusal must terminate even when the consumer polls again"
        );
        result
    };
    assert_eq!(
        result.err(),
        Some(TableError::UnboundWord {
            word: CellWord::from(999_u64)
        })
    );
    assert_eq!(published, vec![0_u32]);
    assert_eq!(polled, 2_usize);
}

#[test]
fn translated_ids_must_fit_and_nodes_cannot_alias_null() {
    check_identifiers(&super::factory::new(Off));
}

fn check_identifiers<P>(policy: &P)
where
    P: PackingServicePort,
{
    let mut worker = crate::scan::service_test::worker(
        Store::default().worker(WorkerShare(Count::from(1_usize))),
    );
    let mut store = worker.writes();
    let prepared = store.prepare(&sample_shape());
    let mut writer = store.write(&prepared, RowCount::from(1_usize));
    let file = CellWord::from(2_u64);
    let node = CellWord::from(u64::from(u32::MAX));
    let word = CellWord::from(3_u64);
    writer.row(&[file, node, word, CellWord::from(99_u64)]);
    let table = writer.finish();
    let mut nums = MapNumbers {
        files: vec![(0, u64::from(u32::MAX)), (2, 1_u64 << 32_u32)],
        words: vec![(3, u64::MAX)],
        fail_word: None,
    };
    for (column, expected) in [
        (0_u32, TableError::UnboundFile { file }),
        (1_u32, TableError::UnboundNode { node }),
        (2_u32, TableError::UnboundWord { word }),
    ] {
        let result = P::Session::from((policy, store.reborrow(), &mut nums)).pack(
            &table,
            CellWord::from(0_u64),
            &[ColumnNumber::from(column)],
        );
        assert_eq!(result.err(), Some(expected));
    }
}
