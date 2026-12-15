//! Project the selected public catalog into a shape for the table fixture.
use ryo_language as subject;
use ryo_language::{CatalogService, Relation};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;
use subject::Catalog as _;

/// Builds a `Shape` matching every declared column of catalog `relation`.
pub(crate) fn catalog_shape(relation: Relation) -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}
