//! The `source_dependency` relation's cases.

use super::item::Declaration;
use crate::catalog::schema::SourceDependencyRow;
use crate::cells::types::FileId;
use crate::terms::types::Symbol;
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

fn row() -> SourceDependencyRow {
    SourceDependencyRow {
        source: FileId::from(3_u32),
        target: FileId::from(5_u32),
        span: ByteSpan {
            start: Offset::from(7_u32),
            end: Offset::from(11_u32),
        },
        written: Symbol::from(13_u32),
    }
}

#[test]
fn a_row_is_4_numbers_in_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(5_u64),
        CellWord::from(30_064_771_083_u64),
        CellWord::from(13_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(row());
    crate::cases::words(&actual, &expected);
}
