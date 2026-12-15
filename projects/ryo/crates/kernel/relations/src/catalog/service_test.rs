//! Catalog regression cases.
use crate::{
    CatalogService, DescriptionService,
    catalog::interface::Catalog as _,
    catalog::interface::RelationsItem,
    catalog::types::{
        ColumnKeyness, ColumnLookup, FactForm, FilledKey, NodeExtent, Provenance, Relation,
        RelationLookup, RelationNotes, RelationSize, RowScope, TreeReading,
    },
    description::interface::Description as _,
};
fn count(predicate: impl Fn(Relation) -> bool) -> usize {
    CatalogService
        .all()
        .iter()
        .filter(|relation| predicate(**relation))
        .count()
}
fn key(relation: &str, column: &str) -> ColumnKeyness {
    let RelationLookup::Found(relation) = CatalogService.relation_named(relation.into()) else {
        panic!("missing relation")
    };
    let ColumnLookup::Found(column) = CatalogService.column_named(relation, column.into()) else {
        panic!("missing column")
    };
    CatalogService.is_key(column)
}

#[test]
fn the_list_names_as_many_relations_as_the_catalog_has() {
    macro_rules! count { ($( $group:ident { $( $item:ident $module:ident $row:ident $col:ident ; )* } )*) => {
    assert_eq!([$($(stringify!($item)),*,)*].len(), CatalogService.all().len());
}; }
    crate::each_relation!(count);
}

#[test]
fn every_relation_is_found_by_its_name() {
    assert_eq!(CatalogService.all().len(), 82);
    for (index, &relation) in CatalogService.all().iter().enumerate() {
        assert_eq!(usize::from(CatalogService.number_of(relation)), index);
        assert_eq!(
            CatalogService.relation_named(CatalogService.name(relation)),
            RelationLookup::Found(relation)
        );
    }
}

#[test]
fn a_name_no_relation_has_finds_nothing() {
    let names = [
        "nothing",
        "",
        "Function",
        "syntAx-child",
        "syntax-children",
        "é",
        "function\0",
    ];
    for name in names {
        assert_eq!(
            CatalogService.relation_named(name.into()),
            RelationLookup::NotARelation,
            "{name:?}"
        );
    }
    let owned = String::from("syntax-child");
    assert_eq!(
        CatalogService.relation_named(owned.as_str().into()),
        RelationLookup::Found(Relation::SyntaxChild)
    );
}

#[test]
fn function_has_four_columns() {
    assert_eq!(CatalogService.columns(Relation::Function).len(), 4);
}

#[test]
fn a_column_is_found_by_name_in_its_relation() {
    let result = CatalogService.column_named(Relation::Function, "name".into());
    let ColumnLookup::Found(col) = result else {
        panic!("missing name column")
    };
    assert_eq!(CatalogService.relation_of(col), Relation::Function);
    assert_eq!(
        CatalogService.kind(col),
        ryo_table::table::types::CellKind::Symbol
    );
}

#[test]
fn a_key_column_says_which_row_it_is() {
    assert_eq!(key("function", "id"), ColumnKeyness::Key);
    assert_eq!(key("function", "name"), ColumnKeyness::Plain);
    assert_eq!(key("syntax-child", "child"), ColumnKeyness::Key);
    assert_eq!(key("call-argument", "expression"), ColumnKeyness::Key);
    assert_eq!(key("syntax-tree", "id"), ColumnKeyness::Key);
}

#[test]
fn the_engine_gives_the_files_and_the_manifests_are_the_projects() {
    assert_eq!(
        DescriptionService.provenance_of(Relation::FilesystemFile),
        Provenance::Engine
    );
    assert_eq!(
        DescriptionService.provenance_of(Relation::PackageDependency),
        Provenance::Manifests
    );
    assert_eq!(
        DescriptionService.provenance_of(Relation::Function),
        Provenance::Trees
    );
}

#[test]
fn the_catalog_lists_the_function_relation() {
    assert!(CatalogService.all().contains(&Relation::Function));
}

#[test]
fn catalog_fake_contract() {
    let ColumnLookup::Found(column) =
        CatalogService.column_named(Relation::Function, "file".into())
    else {
        panic!("missing file")
    };
    assert_eq!(
        CatalogService.kind(column),
        ryo_table::table::types::CellKind::File
    );
    assert_eq!(
        CatalogService.column_named(Relation::Function, "absent".into()),
        ColumnLookup::NotAColumn
    );
}

#[test]
fn every_catalog_relation_declares_its_scope() {
    assert_eq!(
        count(|relation| CatalogService.scope_of(relation) == RowScope::Project),
        8
    );
}

#[test]
fn every_catalog_relation_declares_whether_it_needs_notes() {
    let original = [
        Relation::AnalyzedSource,
        Relation::SourceDependency,
        Relation::ProjectNamespaceMembership,
    ];
    for &relation in CatalogService.all() {
        assert_eq!(
            DescriptionService.needs_notes(relation) == RelationNotes::Needed,
            original.contains(&relation),
            "{relation:?}"
        );
    }
}

#[test]
fn node_table_relations() {
    assert_eq!(
        count(|relation| matches!(CatalogService.fact_form(relation), FactForm::NodeTable(_))),
        4
    );
}

#[test]
fn every_typed_column_has_the_same_dispatch_ordinal() {
    use crate::catalog::collections::relations::interface::ErasedColumns;
    fn check<I>(item: &I, tag: fn(I::Column) -> crate::catalog::types::Column)
    where
        I: ErasedColumns,
        crate::catalog::types::CatalogMembership: From<[I; 0]>,
    {
        assert_eq!(I::COLUMNS.len(), I::TYPED_COLUMNS.len());
        for &column in I::TYPED_COLUMNS {
            let index = usize::try_from(u32::from(item.ordinal(column))).expect("column index");
            assert_eq!(I::COLUMNS.get(index), Some(&tag(column)));
            assert_eq!(I::kinds()[index], item.kind(column));
        }
    }
    macro_rules! check_columns {
        ($( $group:ident { $( $item:ident $module:ident $row:ident $col:ident ; )* } )*) => {
            $($(check(&crate::catalog::types::$item, crate::catalog::types::Column::$item);)*)*
        };
    }
    crate::each_relation!(check_columns);
}

#[test]
fn node_table_relations_map_every_column_once() {
    fn check<I>()
    where
        crate::catalog::types::CatalogMembership: From<[I; 0]>,
        I::Column: Eq,
        I: RelationsItem,
    {
        match I::FORM {
            FactForm::NodeTable(_) => {
                assert_eq!(I::NODE_COLUMNS.len(), I::TYPED_COLUMNS.len());
                for col in I::TYPED_COLUMNS {
                    assert_eq!(
                        I::NODE_COLUMNS
                            .iter()
                            .filter(|column| &column.column == col)
                            .count(),
                        1
                    );
                }
            }
            FactForm::Filled { .. } => assert!(I::NODE_COLUMNS.is_empty()),
        }
    }
    macro_rules! check_all { ($( $g:ident { $( $index:ident $m:ident $relation:ident $column:ident ; )* } )*) => { $($(check::<crate::catalog::types::$index>();)*)* }; }
    crate::each_relation!(check_all);
}

#[test]
fn every_relation_declares_what_its_form_requires() {
    for &relation in CatalogService.all() {
        match CatalogService.fact_form(relation) {
            FactForm::NodeTable(_) => assert_eq!(CatalogService.key_columns(relation), []),
            FactForm::Filled {
                key: FilledKey::Many(column) | FilledKey::Unique(column),
                ..
            } => assert!(CatalogService.columns(relation).contains(&column)),
            FactForm::Filled {
                key: FilledKey::Whole,
                ..
            } => assert!(
                CatalogService
                    .key_columns(relation)
                    .iter()
                    .all(|column| CatalogService.relation_of(*column) == relation)
            ),
        }
    }
}

#[test]
fn relations_that_promise_a_fill_by_key() {
    assert_eq!(
        count(|relation| !CatalogService.key_columns(relation).is_empty()),
        17
    );
}

#[test]
fn declared_key_columns() {
    assert_eq!(
        CatalogService
            .all()
            .iter()
            .map(|relation| CatalogService.key_columns(*relation).len())
            .sum::<usize>(),
        19
    );
}

#[test]
fn key_columns_that_are_not_their_relations_own_once() {
    for &relation in CatalogService.all() {
        let keys = CatalogService.key_columns(relation);
        for key in keys {
            assert_eq!(CatalogService.relation_of(*key), relation);
            assert!(CatalogService.columns(relation).contains(key));
            assert_eq!(keys.iter().filter(|column| *column == key).count(), 1);
        }
    }
}

#[test]
fn a_keys_only_column_is_plain() {
    for (relation, name) in [(Relation::Scope, "child"), (Relation::TokenLink, "source")] {
        let ColumnLookup::Found(column) = CatalogService.column_named(relation, name.into()) else {
            panic!("missing key")
        };
        assert!(CatalogService.key_columns(relation).contains(&column));
        assert_eq!(CatalogService.is_key(column), ColumnKeyness::Plain);
    }
}

#[test]
fn every_form_names_its_one_extra_fact() {
    assert_eq!(
        count(|relation| matches!(CatalogService.fact_form(relation), FactForm::NodeTable(_))),
        4
    );
    assert_eq!(
        count(|relation| matches!(CatalogService.fact_form(relation), FactForm::Filled { .. })),
        78
    );
}

#[test]
fn tree_reading_names_the_six_relations_the_engine_reads_from_the_tree() {
    for &relation in CatalogService.all() {
        let expected = if [Relation::SyntaxTree, Relation::SemanticSyntax].contains(&relation) {
            TreeReading::Nodes
        } else if [Relation::SyntaxChild, Relation::SemanticChild].contains(&relation) {
            TreeReading::Edges
        } else if relation == Relation::SourceLocation {
            TreeReading::Places
        } else if relation == Relation::TokenLink {
            TreeReading::TokenLinks
        } else {
            TreeReading::Filled
        };

        assert_eq!(CatalogService.tree_reading(relation), expected);
    }
}

#[test]
fn relations_of_one_row_for_a_file() {
    assert_eq!(
        count(|relation| matches!(
            CatalogService.fact_form(relation),
            FactForm::Filled {
                size: RelationSize::PerFile,
                ..
            }
        )),
        8
    );
}

#[test]
fn relations_of_rows_for_each_element() {
    assert_eq!(
        count(|relation| matches!(
            CatalogService.fact_form(relation),
            FactForm::Filled {
                size: RelationSize::PerElement,
                ..
            }
        )),
        70
    );
}

#[test]
fn relations_of_a_row_for_a_pair() {
    assert_eq!(
        count(|relation| matches!(
            CatalogService.fact_form(relation),
            FactForm::Filled {
                size: RelationSize::PerPair,
                ..
            }
        )),
        0
    );
}

#[test]
fn node_table_relations_of_the_own_tree() {
    assert_eq!(
        count(|relation| CatalogService.fact_form(relation) == FactForm::NodeTable(NodeExtent::Own)),
        2
    );
}

#[test]
fn node_table_relations_of_the_embedded_segments_too() {
    assert_eq!(
        count(|relation| CatalogService.fact_form(relation)
            == FactForm::NodeTable(NodeExtent::Embedded)),
        2
    );
}

#[test]
fn is_key_equals_the_twelve_columns_it_replaces() {
    let expected = [
        ("syntax-tree", "id"),
        ("source-location", "id"),
        ("syntax-child", "child"),
        ("function", "id"),
        ("comment", "id"),
        ("prose", "id"),
        ("reference", "occurrence"),
        ("static-call", "occurrence"),
        ("call-argument", "expression"),
        ("resolves", "occurrence"),
        ("string-literal", "occurrence"),
        ("bytes-literal", "occurrence"),
        ("document-link", "id"),
        ("impl-block", "id"),
    ];
    let mut found = 0;
    for &relation in CatalogService.all() {
        for &column in CatalogService.columns(relation) {
            let pair = (
                <&str>::from(CatalogService.name(relation)),
                <&str>::from(CatalogService.column_name(column)),
            );
            assert_eq!(
                CatalogService.is_key(column) == ColumnKeyness::Key,
                expected.contains(&pair),
                "{pair:?}"
            );
            found += usize::from(expected.contains(&pair));
        }
    }
    assert_eq!(found, expected.len());
}

#[test]
fn catalog_protocol_spellings_match_exported_values() {
    use crate::catalog::types::NameRef;
    const NUMBER_LITERAL: NameRef<'static> = NameRef("number");
    assert_eq!(<&str>::from(NameRef::NUMBER), "number");
    assert_eq!(NUMBER_LITERAL, NameRef::NUMBER);
    assert_eq!(<&str>::from(NameRef::SOURCE), "source");
    assert_eq!(<&str>::from(NameRef::PARENT), "parent");
    assert_eq!(<&str>::from(NameRef::CONTEXT), "context");
    assert_eq!(
        <&str>::from(NameRef::SYNTAX_ERRORS),
        "the file has syntax errors"
    );
    assert_eq!(
        <&str>::from(NameRef::UNPARSED),
        "the file could not be parsed"
    );
}

#[test]
fn new_catalog_relations_expose_expected_metadata_and_columns() {
    use crate::catalog::types::{
        Class, Column, DocumentLinkColumn, FilesystemLineColumn, ImplBlockColumn,
        OptionalCapability, RelationPromise, TypeBoundColumn,
    };

    struct ExpectedRelation {
        name: &'static str,
        relation: Relation,
        class: Class,
        provenance: Provenance,
        promise: RelationPromise,
        form: FactForm,
        keys: &'static [Column],
        columns: &'static [&'static str],
    }

    let cases = [
        ExpectedRelation {
            name: "filesystem.line",
            relation: Relation::FilesystemLine,
            class: Class::Engine,
            provenance: Provenance::Engine,
            promise: RelationPromise::Optional(OptionalCapability::FilesystemLine),
            form: FactForm::Filled {
                key: FilledKey::Whole,
                size: RelationSize::PerElement,
            },
            keys: &[
                Column::FilesystemLine(FilesystemLineColumn::File),
                Column::FilesystemLine(FilesystemLineColumn::Line),
            ],
            columns: &["file", "line", "span", "text"],
        },
        ExpectedRelation {
            name: "document-link",
            relation: Relation::DocumentLink,
            class: Class::Document,
            provenance: Provenance::Trees,
            promise: RelationPromise::Optional(OptionalCapability::DocumentLink),
            form: FactForm::Filled {
                key: FilledKey::Unique(Column::DocumentLink(DocumentLinkColumn::Id)),
                size: RelationSize::PerElement,
            },
            keys: &[Column::DocumentLink(DocumentLinkColumn::Id)],
            columns: &["id", "owner", "target", "file", "span"],
        },
        ExpectedRelation {
            name: "impl-block",
            relation: Relation::ImplBlock,
            class: Class::Code,
            provenance: Provenance::Trees,
            promise: RelationPromise::Optional(OptionalCapability::ImplBlock),
            form: FactForm::Filled {
                key: FilledKey::Unique(Column::ImplBlock(ImplBlockColumn::Id)),
                size: RelationSize::PerElement,
            },
            keys: &[Column::ImplBlock(ImplBlockColumn::Id)],
            columns: &["id", "self-type", "kind", "file", "span"],
        },
        ExpectedRelation {
            name: "type-bound",
            relation: Relation::TypeBound,
            class: Class::Code,
            provenance: Provenance::Trees,
            promise: RelationPromise::Optional(OptionalCapability::TypeBound),
            form: FactForm::Filled {
                key: FilledKey::Many(Column::TypeBound(TypeBoundColumn::Occurrence)),
                size: RelationSize::PerElement,
            },
            keys: &[Column::TypeBound(TypeBoundColumn::Occurrence)],
            columns: &["occurrence", "owner", "param", "bound", "file", "span"],
        },
    ];

    for case in cases {
        assert_eq!(
            CatalogService.relation_named(case.name.into()),
            RelationLookup::Found(case.relation)
        );
        assert_eq!(DescriptionService.class_of(case.relation), case.class);
        assert_eq!(
            DescriptionService.provenance_of(case.relation),
            case.provenance
        );
        assert_eq!(DescriptionService.promise_of(case.relation), case.promise);
        assert_eq!(CatalogService.fact_form(case.relation), case.form);
        assert_eq!(CatalogService.key_columns(case.relation), case.keys);
        let actual_columns: Vec<&str> = CatalogService
            .columns(case.relation)
            .iter()
            .map(|&col| <&str>::from(CatalogService.column_name(col)))
            .collect();
        assert_eq!(actual_columns, case.columns);
    }
}

#[test]
fn bound_sources_keep_scope_tree_strategy_and_misses_distinct() {
    use super::interface::ResolveCatalog as _;
    use super::types::{RelationShape, SourceLookup};
    use crate::description::types::HostKind;
    let kit = instrumentation::recording::Recorder::default();
    let sources = crate::factory::new(kit.clone());
    assert_eq!(
        sources.resolve("syntax-child".into()),
        SourceLookup::Found(RelationShape {
            relation: Relation::SyntaxChild,
            scope: RowScope::File,
            reading: TreeReading::Edges
        })
    );
    assert_eq!(
        sources.resolve("package-dependency".into()),
        SourceLookup::Found(RelationShape {
            relation: Relation::PackageDependency,
            scope: RowScope::Project,
            reading: TreeReading::Filled
        })
    );
    assert_eq!(
        sources.resolve("package-dependenc".into()),
        SourceLookup::Missing
    );
    assert_eq!(
        sources.host_kind(HostKind::Text),
        ryo_table::table::types::CellKind::Symbol
    );
    assert_eq!(
        sources.declared_fields(Relation::PackageDependency).len(),
        16
    );
    let snapshot = kit.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["relations.catalog.resolve"].calls, 3);
}

#[test]
fn each_bound_reader_uses_the_selected_query_recorder() {
    use super::interface::{CatalogServicePort as _, ResolveCatalog as _};
    use super::types::{RelationShape, SourceLookup};
    use crate::description::interface::DescriptionServicePort as _;
    use crate::terms::interface::TermsServicePort as _;
    use crate::terms::types::WordBlock;
    use instrumentation::recording::Recorder;

    let selected = Recorder::default();
    let separate = Recorder::default();
    let readers = crate::factory::new(selected.clone());
    let other = crate::factory::new(separate.clone());
    let catalog = &readers;
    assert_eq!(
        catalog.resolve("package-dependency".into()),
        SourceLookup::Found(RelationShape {
            relation: Relation::PackageDependency,
            scope: RowScope::Project,
            reading: TreeReading::Filled
        })
    );
    assert_eq!(
        other.resolve("unknown-schema".into()),
        SourceLookup::Missing
    );
    let fields = catalog.declared_fields(Relation::PackageDependency);
    let columns = readers
        .description()
        .describe(fields.iter().map(|&column| catalog.field(column)));
    assert_eq!(columns[4].name.as_ref(), "kind");
    let words = readers.terms().words_of(WordBlock::Dependency);
    let reference = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    assert!(
        words.into_iter().map(<&str>::from).eq(reference
            .lines()
            .nth(4)
            .expect("dependency vocabulary")
            .split_ascii_whitespace())
    );

    let thread = &std::thread::current().id();
    let selected_log = selected.snapshot().expect("all reader measurements closed");
    let points = &selected_log.threads[thread].points;
    assert_eq!(points.len(), 4);
    for name in [
        "relations.catalog.resolve",
        "relations.description.columns",
        "relations.terms.words",
        "relations.words.dependency",
    ] {
        assert_eq!(points[name].calls, 1);
    }
    let separate_log = separate.snapshot().expect("independent lookup closed");
    let other_points = &separate_log.threads[thread].points;
    assert_eq!(other_points.len(), 1);
    assert_eq!(other_points["relations.catalog.resolve"].calls, 1);
}

#[test]
fn bound_readers_preserve_the_declared_vocabulary_and_owner() {
    use instrumentation::Off;
    check(&super::factory::new(
        crate::description::factory::new(Off),
        crate::terms::factory::new(Off),
        Off,
    ));
}

fn check(service: &impl super::interface::CatalogServicePort) {
    use crate::catalog::types::{CatalogField, Column, DefinesColumn};
    use crate::description::interface::DescriptionServicePort as _;
    use crate::description::types::ColumnDescription;
    use crate::terms::interface::TermsServicePort as _;
    use crate::terms::types::{Vocabulary, WordBlock};
    use ryo_table::table::types::{CellKind, ColumnName};

    let kind = CatalogField {
        column: Column::Defines(DefinesColumn::Kind),
        name: "kind".into(),
        kind: CellKind::Symbol,
    };
    let expected = vec![ColumnDescription {
        name: ColumnName::from("kind".to_owned()),
        kind: CellKind::Symbol,
        words: Vocabulary::Closed(WordBlock::Declaration),
    }];
    let block = WordBlock::Declaration;
    let owner = ryo_table::table::types::NameText::from("defines");
    let declarations =
        include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture")
            .lines()
            .next()
            .expect("declaration words")
            .split_ascii_whitespace()
            .map(ryo_table::table::types::NameText::from)
            .collect::<Vec<_>>();
    assert_eq!(service.terms().words_of(block), declarations);
    assert_eq!(service.description().describe([kind].into_iter()), expected);
    assert_eq!(service.terms().owner_of(block), owner);
}
