//! Actual primary file identity, reported span and diagnostic categories occupy independent columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::ManifestDiagnosticRow;
use crate::{cells::types::FileId, terms::types::Symbol};
use ryo_table::table::types::{ByteSpan, CellWord, Offset};

#[test]
fn real_file_packed_span_and_diagnostic_categories_keep_column_order() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(21_474_836_489_u64),
        CellWord::from(11_u64),
        CellWord::from(13_u64),
        CellWord::from(15_u64),
        CellWord::from(17_u64),
        CellWord::from(19_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(ManifestDiagnosticRow {
        file: FileId::from(3_u32),
        span: ByteSpan {
            start: Offset::from(5_u32),
            end: Offset::from(9_u32),
        },
        location_kind: Symbol::from(11_u32),
        phase: Symbol::from(13_u32),
        schema: Symbol::from(15_u32),
        code: Symbol::from(17_u32),
        message: Symbol::from(19_u32),
    });
    crate::cases::words(&actual, &expected);
}
