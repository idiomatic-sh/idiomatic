//! Project the selected public catalog into a shape for the table fixture.
use ryo_language as subject;
/// Builds a `Shape` matching every declared column of catalog `relation`.
pub(crate) fn catalog_shape(relation: subject::Relation) -> ryo_table::table::schema::Shape {
    use subject::Catalog as _;
    let cols: Vec<ryo_table::table::types::ShapeColumn> = subject::CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ryo_table::table::types::ShapeColumn {
            name: <&str>::from(subject::CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: subject::CatalogService.kind(column),
        })
        .collect();
    ryo_table::table::schema::Shape::from(cols)
}
