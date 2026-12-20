//! Catalog regression cases.
use super::interface::CatalogServicePort;
use super::types::{RelationShape, SourceLookup};
use crate::catalog::{
    schema::{
        DefinesColumn, DocumentLinkColumn, FilesystemLineColumn, Function, FunctionColumn,
        ImplBlockColumn, SyntaxChild, SyntaxChildColumn, TypeBoundColumn,
    },
    types::{
        CatalogField, CatalogMembership, Class, Column, ColumnKeyness, ColumnLookup, FactForm,
        FilledKey, NameRef, NodeExtent, OptionalCapability, Provenance, Relation, RelationLookup,
        RelationNotes, RelationPromise, RelationSize, RowScope, TreeReading,
    },
};
use crate::cells::interface::CellsServicePort as _;
use crate::cells::interface::RelationsItem;
use crate::cells::types::Locatedness;
use crate::description::interface::DescriptionServicePort as _;
use crate::description::types::{ColumnDescription, HostKind};
use crate::form::interface::FormServicePort as _;
use crate::form::schema::{EncodedEntry, TypedEntry};
use crate::row_writer::interface::RowWriterServicePort as _;
use crate::row_writer::types::{Missing, PartialReport, ReportScope};
use crate::terms::collections::vocabularies;
use crate::terms::interface::TermsServicePort as _;
use crate::terms::types::{Vocabulary, WordBlock};
use instrumentation::Instruments;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::ByteSpan;
use ryo_table::table::types::{CellKind, ColumnName, NameText};

fn count(predicate: impl Fn(Relation) -> bool) -> usize {
    let catalog = catalog(Off);
    catalog
        .all()
        .iter()
        .filter(|relation| predicate(**relation))
        .count()
}
fn key(relation: &str, column: &str) -> ColumnKeyness {
    let catalog = catalog(Off);
    let RelationLookup::Found(relation) = catalog.relation_named(relation.into()) else {
        panic!("missing relation")
    };
    let ColumnLookup::Found(column) = catalog.column_named(relation, column.into()) else {
        panic!("missing column")
    };
    catalog.is_key(column)
}

#[test]
fn the_list_names_as_many_relations_as_the_catalog_has() {
    let catalog = catalog(Off);
    macro_rules! count { ($( $group:ident { $( $item:ident $module:ident $row:ident $col:ident ; )* } )*) => {
    assert_eq!([$($(stringify!($item)),*,)*].len(), catalog.all().len());
}; }
    crate::each_relation!(count);
}

#[test]
fn every_relation_is_found_by_its_name() {
    let catalog = catalog(Off);
    assert_eq!(catalog.all().len(), 82);
    for (index, &relation) in catalog.all().iter().enumerate() {
        assert_eq!(usize::from(catalog.number_of(relation)), index);
        assert_eq!(
            catalog.relation_named(catalog.name(relation)),
            RelationLookup::Found(relation)
        );
    }
}

#[test]
fn a_name_no_relation_has_finds_nothing() {
    let catalog = catalog(Off);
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
            catalog.relation_named(name.into()),
            RelationLookup::NotARelation,
            "{name:?}"
        );
    }
    let owned = String::from("syntax-child");
    assert_eq!(
        catalog.relation_named(owned.as_str().into()),
        RelationLookup::Found(Relation::SyntaxChild)
    );
}

#[test]
fn function_has_four_columns() {
    let catalog = catalog(Off);
    assert_eq!(catalog.columns(Relation::Function).len(), 4);
}

#[test]
fn a_column_is_found_by_name_in_its_relation() {
    let catalog = catalog(Off);
    let result = catalog.column_named(Relation::Function, "name".into());
    let ColumnLookup::Found(col) = result else {
        panic!("missing name column")
    };
    assert_eq!(catalog.relation_of(col), Relation::Function);
    assert_eq!(catalog.kind(col), CellKind::Symbol);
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
    let description = catalog(Off).description();
    assert_eq!(
        description.provenance_of(Relation::FilesystemFile),
        Provenance::Engine
    );
    assert_eq!(
        description.provenance_of(Relation::PackageDependency),
        Provenance::Manifests
    );
    assert_eq!(
        description.provenance_of(Relation::Function),
        Provenance::Trees
    );
}

#[test]
fn the_catalog_lists_the_function_relation() {
    let catalog = catalog(Off);
    assert!(catalog.all().contains(&Relation::Function));
}

#[test]
fn catalog_fake_contract() {
    let catalog = catalog(Off);
    let ColumnLookup::Found(column) = catalog.column_named(Relation::Function, "file".into())
    else {
        panic!("missing file")
    };
    assert_eq!(catalog.kind(column), CellKind::File);
    assert_eq!(
        catalog.column_named(Relation::Function, "absent".into()),
        ColumnLookup::NotAColumn
    );
}

#[test]
fn every_catalog_relation_declares_its_scope() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| catalog.scope_of(relation) == RowScope::Project),
        8
    );
}

#[test]
fn every_catalog_relation_declares_whether_it_needs_notes() {
    let catalog = catalog(Off);
    let description = catalog.description();
    let original = [
        Relation::AnalyzedSource,
        Relation::SourceDependency,
        Relation::ProjectNamespaceMembership,
    ];
    for &relation in catalog.all() {
        assert_eq!(
            description.needs_notes(relation) == RelationNotes::Needed,
            original.contains(&relation),
            "{relation:?}"
        );
    }
}

#[test]
fn node_table_relations() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| matches!(catalog.fact_form(relation), FactForm::NodeTable(_))),
        4
    );
}

#[test]
fn every_typed_column_has_the_same_dispatch_ordinal() {
    fn check<I>(catalog: &impl CatalogServicePort, tag: fn(I::Column) -> Column)
    where
        I: RelationsItem,
        CatalogMembership: From<[I; 0]>,
    {
        let relation = I::RELATION;
        assert_eq!(catalog.columns(relation), I::COLUMNS);
        assert_eq!(catalog.kinds(relation), I::KINDS);
        assert_eq!(I::COLUMNS.len(), I::TYPED_COLUMNS.len());
        for &column in I::TYPED_COLUMNS {
            let ordinal: ColumnNumber = column.into();
            let kind: CellKind = column.into();
            let index = usize::try_from(u32::from(ordinal)).expect("column index");
            assert_eq!(I::COLUMNS.get(index), Some(&tag(column)));
            assert_eq!(I::KINDS[index], kind);
        }
    }
    let catalog = catalog(Off);
    macro_rules! check_columns {
        ($( $group:ident { $( $item:ident $module:ident $row:ident $col:ident ; )* } )*) => {
            $($(check::<crate::catalog::schema::$item>(&catalog, crate::catalog::types::Column::$item);)*)*
        };
    }
    crate::each_relation!(check_columns);
}

#[test]
fn node_table_relations_map_every_column_once() {
    fn check<I>()
    where
        CatalogMembership: From<[I; 0]>,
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
    macro_rules! check_all { ($( $g:ident { $( $index:ident $m:ident $relation:ident $column:ident ; )* } )*) => { $($(check::<crate::catalog::schema::$index>();)*)* }; }
    crate::each_relation!(check_all);
}

#[test]
fn every_relation_declares_what_its_form_requires() {
    let catalog = catalog(Off);
    for &relation in catalog.all() {
        match catalog.fact_form(relation) {
            FactForm::NodeTable(_) => assert_eq!(catalog.key_columns(relation), []),
            FactForm::Filled {
                key: FilledKey::Many(column) | FilledKey::Unique(column),
                ..
            } => assert!(catalog.columns(relation).contains(&column)),
            FactForm::Filled {
                key: FilledKey::Whole,
                ..
            } => assert!(
                catalog
                    .key_columns(relation)
                    .iter()
                    .all(|column| catalog.relation_of(*column) == relation)
            ),
        }
    }
}

#[test]
fn relations_that_promise_a_fill_by_key() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| !catalog.key_columns(relation).is_empty()),
        17
    );
}

#[test]
fn declared_key_columns() {
    let catalog = catalog(Off);
    assert_eq!(
        catalog
            .all()
            .iter()
            .map(|relation| catalog.key_columns(*relation).len())
            .sum::<usize>(),
        19
    );
}

#[test]
fn key_columns_that_are_not_their_relations_own_once() {
    let catalog = catalog(Off);
    for &relation in catalog.all() {
        let keys = catalog.key_columns(relation);
        for key in keys {
            assert_eq!(catalog.relation_of(*key), relation);
            assert!(catalog.columns(relation).contains(key));
            assert_eq!(keys.iter().filter(|column| *column == key).count(), 1);
        }
    }
}

#[test]
fn a_keys_only_column_is_plain() {
    let catalog = catalog(Off);
    for (relation, name) in [(Relation::Scope, "child"), (Relation::TokenLink, "source")] {
        let ColumnLookup::Found(column) = catalog.column_named(relation, name.into()) else {
            panic!("missing key")
        };
        assert!(catalog.key_columns(relation).contains(&column));
        assert_eq!(catalog.is_key(column), ColumnKeyness::Plain);
    }
}

#[test]
fn every_form_names_its_one_extra_fact() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| matches!(catalog.fact_form(relation), FactForm::NodeTable(_))),
        4
    );
    assert_eq!(
        count(|relation| matches!(catalog.fact_form(relation), FactForm::Filled { .. })),
        78
    );
}

#[test]
fn tree_reading_names_the_six_relations_the_engine_reads_from_the_tree() {
    let catalog = catalog(Off);
    for &relation in catalog.all() {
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

        assert_eq!(catalog.tree_reading(relation), expected);
    }
}

#[test]
fn relations_of_one_row_for_a_file() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| matches!(
            catalog.fact_form(relation),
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
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| matches!(
            catalog.fact_form(relation),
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
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| matches!(
            catalog.fact_form(relation),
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
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| catalog.fact_form(relation) == FactForm::NodeTable(NodeExtent::Own)),
        2
    );
}

#[test]
fn node_table_relations_of_the_embedded_segments_too() {
    let catalog = catalog(Off);
    assert_eq!(
        count(|relation| catalog.fact_form(relation) == FactForm::NodeTable(NodeExtent::Embedded)),
        2
    );
}

#[test]
fn is_key_equals_the_twelve_columns_it_replaces() {
    let catalog = catalog(Off);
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
    for &relation in catalog.all() {
        for &column in catalog.columns(relation) {
            let pair = (
                <&str>::from(catalog.name(relation)),
                <&str>::from(catalog.column_name(column)),
            );
            assert_eq!(
                catalog.is_key(column) == ColumnKeyness::Key,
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
    const NUMBER_LITERAL: NameRef<'static> = NameRef::literal("number");
    assert_eq!(<&str>::from(NameRef::NUMBER), "number");
    assert_eq!(NUMBER_LITERAL, NameRef::NUMBER);
    assert_eq!(<&str>::from(NameRef::SOURCE), "source");
    assert_eq!(<&str>::from(NameRef::PARENT), "parent");
    assert_eq!(<&str>::from(NameRef::CONTEXT), "context");
}

#[test]
fn new_catalog_relations_expose_expected_metadata_and_columns() {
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

    let catalog = catalog(Off);
    let description = catalog.description();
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
            catalog.relation_named(case.name.into()),
            RelationLookup::Found(case.relation)
        );
        assert_eq!(description.class_of(case.relation), case.class);
        assert_eq!(description.provenance_of(case.relation), case.provenance);
        assert_eq!(description.promise_of(case.relation), case.promise);
        assert_eq!(catalog.fact_form(case.relation), case.form);
        assert_eq!(catalog.key_columns(case.relation), case.keys);
        let actual_columns: Vec<&str> = catalog
            .columns(case.relation)
            .iter()
            .map(|&col| <&str>::from(catalog.column_name(col)))
            .collect();
        assert_eq!(actual_columns, case.columns);
    }
}

#[test]
fn bound_sources_keep_scope_tree_strategy_and_misses_distinct() {
    let kit = Recorder::default();
    let sources = catalog(kit.clone());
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
    assert_eq!(sources.host_cell_kind(HostKind::Text), CellKind::Symbol);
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
    let selected = Recorder::default();
    let separate = Recorder::default();
    let readers = catalog(selected.clone());
    let other = catalog(separate.clone());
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
    assert_eq!(columns.0[4].name.as_ref(), "kind");
    let words = readers.terms().words_of(WordBlock::Dependency);
    let reference = include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture");
    assert!(
        words.0.into_iter().map(<&str>::from).eq(reference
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
    let terms = crate::terms::factory::new(
        Off,
        vocabularies::declaration_kind::factory::new(Off),
        vocabularies::parameter_kind::factory::new(Off),
        vocabularies::value_kind::factory::new(Off),
        vocabularies::mapping_kind::factory::new(Off),
        vocabularies::dependency_kind::factory::new(Off),
        vocabularies::dependency_origin::factory::new(Off),
    );
    let cells = crate::cells::factory::new(Off);
    let writer = crate::row_writer::factory::new(Off);
    let form = crate::form::factory::new(cells.clone(), writer.clone(), Off);
    check(&super::factory::new(
        crate::description::factory::new(Off),
        terms,
        cells,
        writer,
        form,
        Off,
    ));
}

fn check(service: &impl CatalogServicePort) {
    assert_eq!(
        service.cells().location(ByteSpan::NO_SPAN),
        Locatedness::Absent
    );
    let partial = PartialReport::Project("unavailable".into(), Missing::Any);
    assert_eq!(
        service
            .row_writer()
            .deliver(ReportScope::Project, "unavailable".into(), Missing::Any),
        partial
    );
    let entry = TypedEntry::Partial {
        relation: Relation::Function,
        scope: ReportScope::Project,
        report: "unavailable".into(),
        missing: Missing::Any,
    };
    assert_eq!(
        service.form().project_rows([entry]).collect::<Vec<_>>(),
        [EncodedEntry::Partial(Relation::Function, partial)]
    );
    assert_eq!(Function::RELATION, Relation::Function);
    assert_eq!(SyntaxChild::RELATION, Relation::SyntaxChild);
    let function_fields = [
        Column::Function(FunctionColumn::Id),
        Column::Function(FunctionColumn::Name),
        Column::Function(FunctionColumn::File),
        Column::Function(FunctionColumn::Span),
    ];
    let edge_fields = [
        Column::SyntaxChild(SyntaxChildColumn::Parent),
        Column::SyntaxChild(SyntaxChildColumn::Child),
        Column::SyntaxChild(SyntaxChildColumn::Ordinal),
        Column::SyntaxChild(SyntaxChildColumn::Field),
        Column::SyntaxChild(SyntaxChildColumn::File),
    ];
    let edge = SourceLookup::Found(RelationShape {
        relation: Relation::SyntaxChild,
        scope: RowScope::File,
        reading: TreeReading::Edges,
    });
    assert_eq!(service.resolve("syntax-child".into()), edge);
    assert_eq!(
        service.resolve("syntax-children".into()),
        SourceLookup::Missing
    );
    assert_eq!(service.declared_fields(Relation::Function), function_fields);
    assert_eq!(service.declared_fields(Relation::SyntaxChild), edge_fields);
    assert_eq!(
        service.field(Column::Function(FunctionColumn::Name)).kind,
        CellKind::Symbol
    );
    assert_eq!(
        service
            .field(Column::SyntaxChild(SyntaxChildColumn::Ordinal))
            .kind,
        CellKind::Number
    );
    assert_eq!(service.host_cell_kind(HostKind::Text), CellKind::Symbol);
    assert_eq!(service.host_cell_kind(HostKind::Number), CellKind::Number);
    assert_eq!(service.host_cell_kind(HostKind::File), CellKind::File);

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
    let owner = NameText::from("defines");
    let declarations =
        include_str!("../../tests/fixtures/terms/closed-vocabularies/expected.capture")
            .lines()
            .next()
            .expect("declaration words")
            .split_ascii_whitespace()
            .map(NameText::from)
            .collect::<Vec<_>>();
    assert_eq!(service.terms().words_of(block).0, declarations);
    assert_eq!(
        service.description().describe([kind].into_iter()).0,
        expected
    );
    assert_eq!(service.terms().owner_of(block), owner);
}

/// Assemble the catalog in the unit test caller.
pub(crate) fn catalog(instruments: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let writer = crate::row_writer::factory::new(instruments.clone());
    let description = crate::description::factory::new(instruments.clone());
    let terms = crate::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments.clone()),
    );
    let cells = crate::cells::factory::new(instruments.clone());
    let form = crate::form::factory::new(cells.clone(), writer.clone(), instruments.clone());
    crate::factory::new(description, terms, cells, writer, form, instruments)
}
