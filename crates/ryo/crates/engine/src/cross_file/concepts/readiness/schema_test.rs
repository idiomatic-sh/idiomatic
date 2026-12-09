//! Unit tests for path admission checks and Decision 22 reversed/fallback span placement.

use super::schema::{locate_emit_candidates, resolve_admitted_paths};
use super::types::LocateCache;
use crate::cross_file::types::RequestFile;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{FilePath, SourcePath};
use ryo_operators::PlanNodeId;
use ryo_programs::BoundEmit;
use ryo_relations::FileId;
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, Shape, ShapeColumn,
    TableWrite as _, WorkerShare,
};
use ryo_tree::{Line, LineColumn, LocateService};

#[test]
fn resolve_admitted_paths_rejects_undeclared_and_duplicate_paths() {
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let nums = [FileId::from(10_u32), FileId::from(20_u32)];

    let ok_files = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("b.txt"),
    }];
    assert_eq!(
        resolve_admitted_paths(&ok_files, &inv, &nums),
        Ok(vec![FileId::from(20_u32)])
    );

    let missing = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("z.txt"),
    }];
    let err = resolve_admitted_paths(&missing, &inv, &nums).expect_err("refused");
    assert!(matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "undeclared path z.txt"));

    let dup = [
        RequestFile::Absent {
            file: FileId::from(0_u32),
            path: SourcePath::from("a.txt"),
        },
        RequestFile::Absent {
            file: FileId::from(1_u32),
            path: SourcePath::from("a.txt"),
        },
    ];
    let err2 = resolve_admitted_paths(&dup, &inv, &nums).expect_err("refused");
    assert!(matches!(err2, FileRefusal::Project(msg) if msg.as_ref() == "duplicate admitted path"));
}

#[test]
fn locate_emit_candidates_rejects_reversed_span_and_falls_back_to_second_key() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("s1".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("s2".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);

    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        subject: ColumnNumber::from(0_u32),
        key: Box::from([ColumnNumber::from(1_u32), ColumnNumber::from(2_u32)]),
    };

    let mut bytes_map = FxHashMap::default();
    let _prev = bytes_map.insert(FileId::from(0_u32), FileBytes::from(&b"ab\ncd"[..]));
    let mut cache = LocateCache::new(LocateService::new(Off));

    // Reversed span (start=4, end=2) is rejected.
    let mut w_rev =
        ryo_operators::run::service::write(&mut buffers, &prep, RowCount::from(1_usize));
    w_rev.row(&[
        CellWord::from(0_u64),
        CellWord::from((4_u64 << 32_u32) | 2_u64),
        CellWord::from(1_u64),
    ]);
    let t_rev = w_rev.finish();
    let rev_err = locate_emit_candidates(
        &mut buffers,
        &t_rev,
        &shape,
        &emit,
        &bytes_map,
        &mut cache,
        &Off,
    )
    .err();
    assert!(matches!(rev_err, Some(FileRefusal::Answer(_))));

    // First key span ends beyond bytes (end=100), falls back to second key span at offset 3 (line 2, col 1).
    let mut w_fb = ryo_operators::run::service::write(&mut buffers, &prep, RowCount::from(1_usize));
    w_fb.row(&[
        CellWord::from(0_u64),
        CellWord::from(100_u64),
        CellWord::from((3_u64 << 32_u32) | 5_u64),
    ]);
    let t_fb = w_fb.finish();
    let places = locate_emit_candidates(
        &mut buffers,
        &t_fb,
        &shape,
        &emit,
        &bytes_map,
        &mut cache,
        &Off,
    )
    .expect("locates");
    assert_eq!(places.len(), 1_usize);
    assert_eq!(places[0].line, Line::from(2_u32));
    assert_eq!(places[0].column, LineColumn::from(1_u32));
}
