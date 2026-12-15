//! Distinct occurrence and representative IDs protect the shared row contract.
use super::item::Declaration;
use crate::catalog::schema::ExpressionShapeRow;
use crate::cells::types::{FileId, NodeId};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn opaque_class_retains_original_occurrence_span() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(11_u64),
        CellWord::from(7_u64),
        CellWord::from(47_244_640_269_u64),
    ];
    let actual = crate::cells::service_test::encode::<Declaration>(ExpressionShapeRow {
        id: NodeId::from(3_u64),
        shape: NodeId::from(11_u64),
        file: FileId::from(7_u32),
        span: ByteSpan {
            start: Offset::from(11_u32),
            end: Offset::from(13_u32),
        },
    });
    crate::cases::words(&actual, &expected);
}
