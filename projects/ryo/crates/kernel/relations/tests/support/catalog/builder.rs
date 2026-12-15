//! Exercise static and factory-bound catalog readers on the same cold workloads.
use instrumentation::Off;
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::catalog::types::RelationLookup;
use std::hint;

/// Check the borrowed column slices and name lookups in separate measurement intervals.
pub(crate) fn catalog_workloads(mut observe: impl FnMut(fn())) {
    observe(|| {
        columns(&CatalogService);
        columns(&ryo_relations::factory::new(Off).catalog());
    });
    observe(|| {
        names(&CatalogService);
        names(&ryo_relations::factory::new(Off).catalog());
    });
}

/// Every catalog entry lends the same static columns on repeated access.
fn columns(catalog: &impl Catalog) {
    let mut total = 0;
    for &relation in catalog.all() {
        let first = hint::black_box(catalog.columns(relation));
        assert!(
            std::ptr::eq(first, catalog.columns(relation)),
            "repeated lookups must borrow the same columns"
        );
        total += first.len();
    }
    assert_eq!(
        catalog.all().len(),
        82,
        "all relation descriptors are present"
    );
    assert!(
        total > 82,
        "the workload must traverse all relation columns"
    );
}

/// Exercise a hit for every entry and a miss for an undeclared name.
fn names(catalog: &impl Catalog) {
    for &relation in catalog.all() {
        let name = hint::black_box(catalog.name(relation));
        assert_eq!(
            catalog.relation_named(name),
            RelationLookup::Found(relation),
            "every catalog name must round-trip"
        );
    }
    let missing = hint::black_box("missing relation");
    assert_eq!(
        catalog.relation_named(missing.into()),
        RelationLookup::NotARelation,
        "an absent name must stay absent"
    );
}
