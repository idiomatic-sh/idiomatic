//! Substitute walk dependencies and exercise the public fill and reset contracts.

use super::super::service::WalkMetadataService;
use super::super::use_case::{PythonWalkScratch, WalkPorts};
use crate::domain::format_syntax::types::FormatInput;
use crate::domain::labels::interface::OrderedFieldNames;
use crate::domain::model::interface::Model;
use crate::domain::model::service::ModelService;
use crate::domain::model::types::{KeyTable, KeyTableState};
use crate::domain::model_view::types::PythonWalk;
use crate::domain::raw_format::types::BraceFormatResult;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::walking::{declared_keys, walk_words, whole_demand, with_parsed};
use crate::outbound::brace_format::interface::BraceFormatPort;
use ryo_language::{
    CellWord, ColumnNumber, Count, Demand, FactAnswer, FactSource as _, FieldNames,
    FileSources as _, FillExtent, Fillers as _, NameText, Relation, WalkFiles,
    walk::interface::WalkUseCase as _,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Record the two table resets, retaining the model's real cleanup behavior.
struct ObservedModel(Arc<AtomicUsize>, ModelService<QuietKit>);

impl crate::domain::model::interface::PrepareKeyTable for ObservedModel {
    fn prepare_key_table<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        count: Count,
    ) -> KeyTableState {
        self.1.prepare_key_table(table, count)
    }
}

impl Model for ObservedModel {
    fn reserve_pending<Class, Word>(
        &self,
        table: &mut KeyTable<Class, Word>,
        additional: Count,
    ) -> KeyTableState {
        self.1.reserve_pending(table, additional)
    }
    fn refuse_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        self.1.refuse_key_table(table);
    }
    fn clear_key_table<Class, Word>(&self, table: &mut KeyTable<Class, Word>) {
        assert_eq!(table.state, KeyTableState::Partial);
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        self.1.clear_key_table(table);
    }
}

/// Substitute a recognizable field table.
struct SelectedFields;
impl OrderedFieldNames for SelectedFields {
    fn names(&self) -> FieldNames {
        FieldNames(vec![NameText::from("selected-field")])
    }
}

/// Parse a known format for a plain input so every projection has an observable answer.
struct SelectedBrace<B> {
    /// Native implementation used for the synthetic format.
    parser: B,
    /// Number of decoded inputs presented to this grammar.
    calls: Arc<AtomicUsize>,
}

impl<B: BraceFormatPort> BraceFormatPort for SelectedBrace<B> {
    fn parse(&self, input: FormatInput<'_>) -> BraceFormatResult {
        assert_eq!(input.0, "plain");
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.parser.parse(FormatInput("{name:03d}"))
    }
}

/// Verify the selected grammar, vocabulary and cleanup through one walk.
pub(in super::super) fn substitutions() {
    let calls = Arc::new(AtomicUsize::new(0));
    let resets = Arc::new(AtomicUsize::new(0));
    let registered = python_walk();
    let formats = crate::format_readers(
        crate::model_names(&QuietKit),
        QuietKit,
        Arc::clone(&registered.ports.literals),
        SelectedBrace {
            parser: crate::ruff_literal_braceformat(QuietKit),
            calls: Arc::clone(&calls),
        },
    );
    let walk = PythonWalk {
        ports: WalkPorts {
            formats,
            metadata: WalkMetadataService::new(
                SelectedFields,
                crate::domain::syntax::service::SyntaxService::new,
                QuietKit,
            ),
            model: ObservedModel(Arc::clone(&resets), ModelService::new(QuietKit)),
            fills: registered.ports.fills,
            indexer: registered.ports.indexer,
            nodes: registered.ports.nodes,
            children: registered.ports.children,
            unresolved: registered.ports.unresolved,
            shape_rows: registered.ports.shape_rows,
            type_rows: registered.ports.type_rows,
            name_facts: registered.ports.name_facts,
            standard: registered.ports.standard,
            identifiers: registered.ports.identifiers,
            numbers: registered.ports.numbers,
            literals: registered.ports.literals,
            evaluations: registered.ports.evaluations,
            terminals: registered.ports.terminals,
            shapes: registered.ports.shapes,
            keys: registered.ports.keys,
            renderer: registered.ports.renderer,
            types: registered.ports.types,
            indentation: registered.ports.indentation,
            language: registered.ports.language,
            annotations: registered.ports.annotations,
            settings: registered.ports.settings,
            syntax: registered.ports.syntax,
            notes: registered.ports.notes,
            instruments: registered.ports.instruments,
        },
    };
    let vocabulary = walk.vocabulary();
    assert_eq!(vocabulary.fields.0, [NameText::from("selected-field")]);
    let mut scratch = PythonWalkScratch::default();
    scratch.file.buffers.keys.state = KeyTableState::Partial;
    scratch.file.buffers.shapes.state = KeyTableState::Partial;
    scratch.file.buffers.keys.classes.push(None);
    scratch.file.buffers.shapes.classes.push(None);
    walk.reset_after_file(&mut scratch);
    assert_eq!(resets.load(Ordering::Relaxed), 2);
    assert_eq!(scratch.file.buffers.keys.state, KeyTableState::Whole);
    assert_eq!(scratch.file.buffers.shapes.state, KeyTableState::Whole);
    assert_eq!(scratch.file.buffers.keys.classes, []);
    assert_eq!(scratch.file.buffers.shapes.classes, []);
    assert_eq!(
        scratch.file.model.words.get_mut().fixed.declared,
        vocabulary.fixed.0
    );
    let mut words = walk_words(&walk).expect("valid vocabulary");
    let sources = WalkFiles::new(&walk, &QuietKit);
    with_parsed(&walk, "'plain'\n", |file| {
        let mut facts = sources.file_source(file);
        for relation in [
            Relation::BraceFormatParse,
            Relation::BraceFormatField,
            Relation::FormatSpecification,
        ] {
            let mut sink = ColumnSink::default();
            let answer = facts.fill(relation, &whole_demand(relation), &mut words, &mut sink);
            assert_eq!(answer, FactAnswer::Answered(FillExtent::Whole));
            assert_eq!(sink.columns.first().map(Vec::len), Some(1), "{relation:?}");
        }
    });
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}

/// Only a supported raw-segment key can restrict a format batch.
pub(in super::super) fn batches() {
    let walk = python_walk();
    let mut words = walk_words(&walk).expect("valid vocabulary");
    let sources = WalkFiles::new(&walk, &QuietKit);
    with_parsed(&walk, "a = '%s'\nb = '{name:03d}'\n", |file| {
        let mut facts = sources.file_source(file);
        for relation in [
            Relation::BraceFormatParse,
            Relation::BraceFormatField,
            Relation::FormatParse,
            Relation::FormatField,
            Relation::FormatSpecification,
            Relation::LiteralExpressionParse,
            Relation::RawFormatField,
            Relation::RawFormatSegment,
        ] {
            let mut all = ColumnSink::default();
            let full_answer = facts.fill(relation, &whole_demand(relation), &mut words, &mut all);
            assert_eq!(
                full_answer,
                FactAnswer::Answered(FillExtent::Whole),
                "{relation:?}"
            );
            assert!(
                all.columns.first().is_some_and(|column| !column.is_empty()),
                "{relation:?}"
            );
            for demand in [
                Demand::Exists,
                Demand::Key {
                    column: ColumnNumber::from(u32::MAX),
                    key: CellWord::from(0),
                },
            ] {
                let mut fallback = ColumnSink::default();
                let answer = facts.fill(relation, &demand, &mut words, &mut fallback);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Whole),
                    "{relation:?}"
                );
                assert_eq!(fallback.columns, all.columns, "{relation:?}");
            }
            if relation == Relation::RawFormatSegment {
                let keys = declared_keys(relation);
                let [(_, index, _)] = keys.as_slice() else {
                    panic!("single raw segment key")
                };
                let key = *all
                    .columns
                    .get(*index)
                    .and_then(|column| column.first())
                    .expect("first literal");
                let column = ColumnNumber::from(u32::try_from(*index).expect("column number fits"));
                let mut selected = ColumnSink::default();
                let answer = facts.fill(
                    relation,
                    &Demand::Key { column, key },
                    &mut words,
                    &mut selected,
                );
                assert_eq!(answer, FactAnswer::Answered(FillExtent::Asked));
                assert_eq!(selected.columns.get(*index), Some(&vec![key]));
            } else {
                let mut decoded = ColumnSink::default();
                let key = *all
                    .columns
                    .first()
                    .and_then(|column| column.first())
                    .expect("first decoded field");
                let demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key,
                };
                let answer = facts.fill(relation, &demand, &mut words, &mut decoded);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Whole),
                    "{relation:?}"
                );
                assert_eq!(decoded.columns, all.columns, "{relation:?}");
            }
        }
    });
}
