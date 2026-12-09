//! Borrowing column slices and resolving relation names allocate nothing.
use ryo_relations::{Catalog as _, CatalogService, RelationLookup};

#[test]
fn columns_answer_a_static_slice() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get().total_blocks;
    let mut total = 0;
    for &relation in CatalogService.all() {
        total += std::hint::black_box(CatalogService.columns(relation)).len();
    }
    let after = dhat::HeapStats::get().total_blocks;
    assert_eq!(CatalogService.all().len(), 82);
    assert!(total > 82);
    assert_eq!(before, after);
    let before_lookup = dhat::HeapStats::get();
    for &relation in CatalogService.all() {
        let name = std::hint::black_box(CatalogService.name(relation));
        assert_eq!(
            CatalogService.relation_named(name),
            RelationLookup::Found(relation)
        );
    }
    let missing = std::hint::black_box("missing relation");
    assert_eq!(
        CatalogService.relation_named(missing.into()),
        RelationLookup::NotARelation
    );
    let after_lookup = dhat::HeapStats::get();
    assert_eq!(before_lookup.total_blocks, after_lookup.total_blocks);
    assert_eq!(before_lookup.curr_bytes, after_lookup.curr_bytes);
}
