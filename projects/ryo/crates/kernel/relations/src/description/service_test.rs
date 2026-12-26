//! Description regression cases.
use super::interface::DescriptionServicePort;
use super::types::ColumnDescription;
use crate::catalog::interface::CatalogServicePort as _;
use crate::catalog::{
    schema::{DefinesColumn, FunctionColumn},
    types::{CatalogField, Column, ColumnKeyness, Relation, RelationPromise},
};
use crate::description::types::{
    HostKind, HostedColumn, HostedRelation, KindVocabularies, KindVocabulary,
};
use crate::terms::types::{Vocabulary, WordBlock};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellKind, ColumnName};
use std::collections::BTreeSet;

#[test]
fn a_column_has_its_vocabulary_and_its_keyness() {
    let catalog = crate::catalog::service_test::catalog(Off);
    let description = super::factory::new(Off);
    assert_eq!(
        description.vocabulary_of(Column::Defines(DefinesColumn::Kind)),
        Vocabulary::Closed(WordBlock::Declaration)
    );
    assert_eq!(
        description.vocabulary_of(Column::Defines(DefinesColumn::Id)),
        Vocabulary::Open
    );
    assert_eq!(
        catalog.is_key(Column::Function(FunctionColumn::Id)),
        ColumnKeyness::Key
    );
    assert_eq!(
        catalog.is_key(Column::Defines(DefinesColumn::Kind)),
        ColumnKeyness::Plain
    );
}

#[test]
fn optional_capability_identities_round_trip_without_weakening_baseline() {
    let catalog = crate::catalog::service_test::catalog(Off);
    let description = super::factory::new(Off);
    let mut capabilities = BTreeSet::new();
    for &relation in catalog.all() {
        if let RelationPromise::Optional(capability) = description.promise_of(relation) {
            assert!(capabilities.insert(capability));
            assert_eq!(super::service::capability_relation(capability), relation);
        }
    }
    assert_eq!(capabilities.len(), 45);
    assert_eq!(
        description.promise_of(Relation::Function),
        RelationPromise::Baseline
    );
}

#[test]
fn host_columns_and_language_vocabularies_keep_the_declared_spellings() {
    let catalog = crate::catalog::service_test::catalog(Off);
    let relation = HostedRelation {
        name: String::from("events").into(),
        columns: vec![HostedColumn {
            name: String::from("code").into(),
            kind: HostKind::Number,
        }],
    };
    assert_eq!(
        catalog.host_cell_kind(relation.columns[0].kind),
        CellKind::Number
    );
    assert_eq!(catalog.host_cell_kind(HostKind::Text), CellKind::Symbol);
    assert_eq!(catalog.host_cell_kind(HostKind::File), CellKind::File);
    assert_eq!(relation.name.as_ref(), "events");
    assert_eq!(relation.columns[0].name.as_ref(), "code");
    let words = KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: String::from("sample-language").into(),
        kinds: vec![String::from("identifier").into()],
        fields: vec![String::from("body").into()],
        fixed: vec![String::from("self").into()],
    }]);
    let vocabulary = &words.0[0];
    assert_eq!(vocabulary.language.as_ref(), "sample-language");
    assert_eq!(vocabulary.kinds[0].as_ref(), "identifier");
    assert_eq!(vocabulary.fields[0].as_ref(), "body");
    assert_eq!(vocabulary.fixed[0].as_ref(), "self");
}

#[test]
fn bound_description_preserves_order_types_and_both_dependency_blocks() {
    let kit = Recorder::default();
    let catalog = crate::catalog::service_test::catalog(kit.clone());
    let reader = catalog.description();
    let columns = reader.describe(
        catalog
            .declared_fields(Relation::PackageDependency)
            .iter()
            .map(|&column| catalog.field(column)),
    );
    assert_eq!(columns.0.len(), 16);
    assert_eq!(
        columns
            .0
            .iter()
            .map(|field| field.name.as_ref())
            .collect::<Vec<_>>(),
        [
            "source",
            "target",
            "binding",
            "package",
            "kind",
            "condition",
            "optional",
            "origin",
            "requirement",
            "exact",
            "branch",
            "tag",
            "revision",
            "interpreter",
            "catalog",
            "replacement"
        ]
    );
    for (index, column) in columns.0.iter().enumerate() {
        assert_eq!(
            column.kind,
            match index {
                0 | 1 => CellKind::File,
                6 | 9 => CellKind::Flag,
                _ => CellKind::Symbol,
            }
        );
        assert_eq!(
            column.words,
            match index {
                4 => Vocabulary::Closed(WordBlock::Dependency),
                7 => Vocabulary::Closed(WordBlock::Origin),
                _ => Vocabulary::Open,
            }
        );
    }
    let snapshot = kit.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["relations.description.columns"].calls, 1);
}

#[test]
fn the_projection_distinguishes_closed_and_open_columns() {
    check(&super::factory::new(Off));
}

fn check(service: &impl DescriptionServicePort) {
    let kind = CatalogField {
        column: Column::Defines(DefinesColumn::Kind),
        name: "kind".into(),
        kind: CellKind::Symbol,
    };
    let id = CatalogField {
        column: Column::Defines(DefinesColumn::Id),
        name: "id".into(),
        kind: CellKind::Node,
    };
    let expected = vec![
        ColumnDescription {
            name: ColumnName::from("kind".to_owned()),
            kind: CellKind::Symbol,
            words: Vocabulary::Closed(WordBlock::Declaration),
        },
        ColumnDescription {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
            words: Vocabulary::Open,
        },
    ];
    assert_eq!(service.describe([kind, id].into_iter()).0, expected);
}
