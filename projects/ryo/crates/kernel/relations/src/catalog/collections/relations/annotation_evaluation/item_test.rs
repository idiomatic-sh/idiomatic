//! A row of the shared relation keeps its file, element, annotation and the two words beside them.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem as _;
use crate::catalog::types::AnnotationEvaluationRow;
use crate::cells::types::{FileId, NodeId};
use crate::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn a_row_holds_its_element_annotation_and_words_beside_its_file() {
    let expected = [
        CellWord::from(3_u64),
        CellWord::from(1_u64),
        CellWord::from(19_u64),
        CellWord::from(23_u64),
        CellWord::from(7_u64),
    ];
    let actual = <Declaration as RelationDeclaration>::Item::words(AnnotationEvaluationRow {
        id: NodeId::from(3_u64),
        root: NodeId::from(1_u64),
        evaluation: Symbol::from(19_u32),
        mode: Symbol::from(23_u32),
        file: FileId::from(7_u32),
    });
    crate::cases::words(&actual, &expected);
}
