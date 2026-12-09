//! Unit tests for `WorkerTransfer` column retention, translation, error order, and lazy streaming.

use super::interface::CarryNumbers;
use super::schema::{CarryBlock, WorkerTransfer};
use instrumentation::Off;
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, RowNumber, Shape, ShapeColumn,
    StoreFactory as _, StoredRead as _, TableError, TableWrite as _, Tables as _, WorkerShare,
};

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct MapNumbers {
    files: Vec<(u64, u64)>,
    words: Vec<(u64, u64)>,
    fail_word: Option<TableError>,
}

impl CarryNumbers for MapNumbers {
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
    let mut store: TestStore =
        Stores::new(ColumnPoolService::new(Off), Off).worker(WorkerShare(Count::from(1_usize)));
    let prepared = store.prepare(&sample_shape());

    // Empty table still validates home.
    let empty_table = store.write(&prepared, RowCount::from(0_usize)).finish();
    let mut missing_home = MapNumbers {
        files: Vec::new(),
        words: Vec::new(),
        fail_word: None,
    };
    let err = WorkerTransfer::new(&mut store, &mut missing_home)
        .pack(&empty_table, CellWord::from(9_u64), &[])
        .err();
    assert_eq!(
        err,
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
    let packed = WorkerTransfer::new(&mut store, &mut nums)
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
    let mut store: TestStore =
        Stores::new(ColumnPoolService::new(Off), Off).worker(WorkerShare(Count::from(1_usize)));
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
    let result = WorkerTransfer::new(&mut store, &mut nums).carry(
        CellWord::from(0_u64),
        stream,
        |id, _packed| published.push(id),
    );
    assert_eq!(
        result.err(),
        Some(TableError::UnboundWord {
            word: CellWord::from(999_u64)
        })
    );
    assert_eq!(published, vec![0_u32]);
    assert_eq!(polled, 2_usize);
}
