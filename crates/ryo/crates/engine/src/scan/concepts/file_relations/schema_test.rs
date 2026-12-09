//! Unit tests for `file_relations::schema` line counting and engine relation classification.

use super::schema::{catalog_shape, classify_engine_relation, count_lines};
use super::types::EngineRelationKind;
use crate::scan::types::FileBytes;
use ryo_relations::{Catalog as _, CatalogService, DescriptionService};
use ryo_table::Count;

#[test]
fn line_counting_handles_empty_trailing_newline_and_final_line() {
    assert_eq!(count_lines(FileBytes::from(&b""[..])), Count::from(0_usize));
    assert_eq!(
        count_lines(FileBytes::from(&b"a\n"[..])),
        Count::from(1_usize)
    );
    assert_eq!(
        count_lines(FileBytes::from(&b"a\nb"[..])),
        Count::from(2_usize)
    );
}

#[test]
fn classify_engine_relation_discovers_all_four_engine_relations() {
    let mut kinds = Vec::new();
    for &rel in CatalogService.all() {
        if let Some(kind) = classify_engine_relation(&CatalogService, &DescriptionService, rel) {
            let shape = catalog_shape(&CatalogService, rel);
            assert_ne!(ryo_table::table::service::columns(&shape), []);
            kinds.push(kind);
        }
    }
    assert!(kinds.contains(&EngineRelationKind::File));
    assert!(kinds.contains(&EngineRelationKind::Executable));
    assert!(kinds.contains(&EngineRelationKind::LineCount));
    assert!(kinds.contains(&EngineRelationKind::ReadFailure));
}
