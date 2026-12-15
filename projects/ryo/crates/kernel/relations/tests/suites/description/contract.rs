//! Physical and vocabulary metadata for parameter fields.
use instrumentation::Off;
use ryo_relations::catalog::interface::{CatalogServicePort as _, ResolveCatalog as _};
use ryo_relations::catalog::types::{Column, ParameterColumn};
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::terms::types::{Vocabulary, WordBlock};
use ryo_table::table::types::{CellKind, ColumnName};

#[test]
fn requested_order_and_duplicate_fields_are_preserved() {
    let catalog = ryo_relations::factory::new(Off).catalog();
    let fields = [
        ParameterColumn::Kind,
        ParameterColumn::Name,
        ParameterColumn::Kind,
    ]
    .map(|column| catalog.field(Column::Parameter(column)));
    let kind = ColumnDescription {
        name: ColumnName::from("kind".to_owned()),
        kind: CellKind::Symbol,
        words: Vocabulary::Closed(WordBlock::Parameter),
    };
    let name = ColumnDescription {
        name: ColumnName::from("name".to_owned()),
        kind: CellKind::Symbol,
        words: Vocabulary::Open,
    };
    assert_eq!(
        catalog.description().describe(fields.into_iter()),
        [kind.clone(), name, kind]
    );
}
