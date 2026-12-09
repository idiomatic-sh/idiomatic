//! Unit tests for `locate_answer_row`.

use super::schema::locate_answer_row;
use crate::scan::types::FileBytes;
use instrumentation::Off;
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, Shape, ShapeColumn,
    TableWrite as _, WorkerShare,
};
use ryo_tree::{FileTree, Line, LineColumn, LocateService, TreeWrite as _};

#[test]
fn locate_answer_row_resolves_span_and_node_columns() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("node".to_owned()),
            kind: CellKind::Node,
        },
    ]);
    let prepared = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut writer =
        ryo_operators::run::service::write(&mut buffers, &prepared, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from((2_u64 << 32_u32) | 4_u64),
        CellWord::from(0_u64),
    ]);
    let table = writer.finish();
    let mut tree = FileTree::default();
    {
        let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
        sink.enter_node(1_u16.into(), 0_u16.into(), 0_u32.into());
        sink.leave_node(4_u32.into());
        let _fin = ryo_tree::tree_write::service::finished(&mut sink);
    }
    let mut locator = LocateService::new(Off);
    let place = locate_answer_row(
        &mut buffers,
        &table,
        &shape,
        RowNumber::from(0_u32),
        &tree,
        FileBytes::from(&b"a\nbc"[..]),
        &mut locator,
    );
    assert_eq!(place.line, Line::from(2_u32));
    assert_eq!(place.column, LineColumn::from(1_u32));
}
