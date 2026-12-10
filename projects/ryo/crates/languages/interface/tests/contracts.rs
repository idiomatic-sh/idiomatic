//! Public `ryo_language` contracts exercised as an external caller.
#![cfg(test)]

use ryo_language as subject;

#[path = "support/project/fake.rs"]
mod project_fixture;
#[path = "support/instruments/recorder.rs"]
mod recorder;
#[path = "support/peer/fake.rs"]
mod second_fixture;
#[path = "support/tables/fake.rs"]
mod store_table;
#[path = "suites/contracts.rs"]
mod suites;
#[path = "support/walk/fake.rs"]
mod walk_fixture;

/// Builds a `Shape` matching every declared column of catalog `relation`.
pub(crate) fn catalog_shape(relation: subject::Relation) -> ryo_table::Shape {
    use subject::Catalog as _;
    let cols: Vec<ryo_table::ShapeColumn> = subject::CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ryo_table::ShapeColumn {
            name: <&str>::from(subject::CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: subject::CatalogService.kind(column),
        })
        .collect();
    ryo_table::Shape::from(cols)
}
