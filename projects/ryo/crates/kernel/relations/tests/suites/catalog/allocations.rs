//! The contract suite and the isolated heap probe exercise the same catalog operations.
use ryo_relations::{
    CatalogService, catalog::interface::Catalog as _, catalog::types::RelationLookup,
};

/// Check the borrowed column slices and name lookups in separate measurement intervals.
pub(crate) fn catalog_workloads(mut observe: impl FnMut(fn())) {
    observe(|| {
        let mut total = 0;
        for &relation in CatalogService.all() {
            total += std::hint::black_box(CatalogService.columns(relation)).len();
        }
        assert_eq!(
            CatalogService.all().len(),
            82,
            "all relation descriptors are present"
        );
        assert!(
            total > 82,
            "the workload must traverse all relation columns"
        );
    });
    observe(|| {
        for &relation in CatalogService.all() {
            let name = std::hint::black_box(CatalogService.name(relation));
            assert_eq!(
                CatalogService.relation_named(name),
                RelationLookup::Found(relation),
                "every catalog name must round-trip"
            );
        }
        let missing = std::hint::black_box("missing relation");
        assert_eq!(
            CatalogService.relation_named(missing.into()),
            RelationLookup::NotARelation,
            "an absent name must stay absent"
        );
    });
}

/// The ordinary contract target checks the same answers and repeated borrows.
#[test]
fn columns_answer_a_static_slice() {
    let mut observed = 0_usize;
    catalog_workloads(|workload| {
        workload();
        observed += 1;
    });
    assert_eq!(observed, 2, "the heap probe must run both operations");
    for &relation in CatalogService.all() {
        let first = std::hint::black_box(CatalogService.columns(relation));
        assert!(std::ptr::eq(first, CatalogService.columns(relation)));
    }
}
