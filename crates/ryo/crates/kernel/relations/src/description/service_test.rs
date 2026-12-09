//! Description regression cases.
use crate::{
    Catalog as _, CatalogService, Column, ColumnKeyness, Description as _, DescriptionService,
    Relation, RelationPromise, Vocabulary, WordBlock,
};

#[test]
fn a_column_has_its_vocabulary_and_its_keyness() {
    use crate::{defines::DefinesColumn, function::FunctionColumn};
    assert_eq!(
        DescriptionService.vocabulary_of(Column::Defines(DefinesColumn::Kind)),
        Vocabulary::Closed(WordBlock::Declaration)
    );
    assert_eq!(
        DescriptionService.vocabulary_of(Column::Defines(DefinesColumn::Id)),
        Vocabulary::Open
    );
    assert_eq!(
        CatalogService.is_key(Column::Function(FunctionColumn::Id)),
        ColumnKeyness::Key
    );
    assert_eq!(
        CatalogService.is_key(Column::Defines(DefinesColumn::Kind)),
        ColumnKeyness::Plain
    );
}

#[test]
fn optional_capability_identities_round_trip_without_weakening_baseline() {
    let mut capabilities = std::collections::BTreeSet::new();
    for &relation in CatalogService.all() {
        if let RelationPromise::Optional(capability) = DescriptionService.promise_of(relation) {
            assert!(capabilities.insert(capability));
            assert_eq!(super::service::capability_relation(capability), relation);
        }
    }
    assert_eq!(capabilities.len(), 44);
    assert_eq!(
        DescriptionService.promise_of(Relation::Function),
        RelationPromise::Baseline
    );
}

#[test]
fn host_columns_and_language_vocabularies_keep_the_declared_spellings() {
    use crate::{HostKind, HostedColumn, HostedRelation, KindVocabularies, KindVocabulary};
    let relation = HostedRelation {
        name: String::from("events").into(),
        columns: vec![HostedColumn {
            name: String::from("code").into(),
            kind: HostKind::Number,
        }],
    };
    assert_eq!(
        CatalogService.host_cell_kind(relation.columns[0].kind),
        ryo_table::CellKind::Number
    );
    assert_eq!(
        CatalogService.host_cell_kind(HostKind::Text),
        ryo_table::CellKind::Symbol
    );
    assert_eq!(
        CatalogService.host_cell_kind(HostKind::File),
        ryo_table::CellKind::File
    );
    assert_eq!(relation.name.as_ref(), "events");
    assert_eq!(relation.columns[0].name.as_ref(), "code");
    let words = KindVocabularies(vec![KindVocabulary {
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
