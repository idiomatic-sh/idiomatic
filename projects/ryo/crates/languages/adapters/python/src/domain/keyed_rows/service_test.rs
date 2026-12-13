//! Unit tests for the `keyed_rows` service.

use super::interface::ReadKeys as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model_names::interface::{FindName, InternNames, ModelNames};
use crate::domain::model_names::types::{FactWords, FixedWords, NameCode, NameTable, NameWords};
use crate::domain::model_view::types::ModelPart;
use crate::domain::qualification::types::Version;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::walking::{whole_demand, with_parsed};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{
    BindingReadRow, CellWord, Cells as _, CellsService, FileId, FrozenDictionary, Intern as _,
    Missing, Position, ReportText, Rows, ScopeRow, TextBytes,
};
use ryo_language::{
    ColumnNumber, Demand, FactAnswer, FactSource as _, FileSources as _, FillExtent, Relation,
    WalkFiles,
};
use ryo_language::{Dictionary, Instruments, NameText, Symbol};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Minimal collector for keyed rows.
struct KeyedSink<T>(Vec<T>);

impl<T> Rows<T> for KeyedSink<T> {
    fn write(&mut self, row: T) {
        self.0.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _cause: ReportText<'_>, _missing: Missing) {}
}

/// A transparent name policy whose clones observe both dictionary writes and index lookups.
#[derive(Clone, Default)]
struct ObservedNames {
    /// Fixed labels emitted by each selected projection.
    fixed: Arc<std::sync::Mutex<Vec<&'static str>>>,
    /// Names interned while building lexical scope and definition tables.
    interns: Arc<AtomicUsize>,
    /// Model name lookups initiated by keyed requests.
    finds: Arc<AtomicUsize>,
    /// Name cells written through the selected dictionary policy.
    writes: Arc<AtomicUsize>,
    /// Interning of one builtin emitted only by the versioned inventory.
    abs: Arc<AtomicUsize>,
}

impl FindName for ObservedNames {
    fn find(&self, table: &NameTable, text: NameText<'_>) -> Option<NameCode> {
        let _before = self.finds.fetch_add(1, Ordering::Relaxed);
        crate::model_names(&QuietKit).find(table, text)
    }
}

impl InternNames for ObservedNames {
    fn intern(&self, table: &mut NameTable, text: NameText<'_>) -> NameCode {
        let _before = self.interns.fetch_add(1, Ordering::Relaxed);
        crate::model_names(&QuietKit).intern(table, text)
    }
}

impl ModelNames for ObservedNames {
    type Batch = <<crate::types::PythonSemantics as crate::types::SemanticProvider<QuietKit>>::Names as ModelNames>::Batch;
    fn batch(&self) -> Self::Batch {
        crate::model_names(&QuietKit).batch()
    }

    fn text_of<'a>(&self, table: &'a NameTable, code: NameCode) -> Option<NameText<'a>> {
        crate::model_names(&QuietKit).text_of(table, code)
    }

    fn builtin_of(&self, table: &NameTable, code: NameCode) -> Option<Version> {
        crate::model_names(&QuietKit).builtin_of(table, code)
    }

    fn word(&self, words: &mut Dictionary<impl Instruments>, text: NameText<'_>) -> Symbol {
        crate::model_names(&QuietKit).word(words, text)
    }

    fn name_word(
        &self,
        names: &NameTable,
        words: &mut Dictionary<impl Instruments>,
        known: &mut NameWords,
        code: NameCode,
    ) -> Symbol {
        let _before = self.writes.fetch_add(1, Ordering::Relaxed);
        crate::model_names(&QuietKit).name_word(names, words, known, code)
    }

    fn fixed_word(
        &self,
        words: &mut Dictionary<impl Instruments>,
        known: &mut FixedWords,
        text: NameText<'static>,
    ) -> Symbol {
        self.fixed
            .lock()
            .expect("fixed labels")
            .push(<&str>::from(text));
        if <&str>::from(text) == "abs" {
            let _before = self.abs.fetch_add(1, Ordering::Relaxed);
        }
        crate::model_names(&QuietKit).fixed_word(words, known, text)
    }

    fn clear_words(&self, known: &mut FactWords) {
        crate::model_names(&QuietKit).clear_words(known);
    }
}

/// Builtins use the linked dictionary policy without requiring any semantic passes.
fn check_selected_builtin() {
    let names = ObservedNames::default();
    let walk = crate::build_walk(
        crate::settings::parser_settings::value::PythonParserSettings::default(),
        QuietKit,
        names.clone(),
        ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
    );
    with_parsed(&walk, "pass\n", |file| {
        let before = file.built;
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let relation = Relation::ImplicitSymbol;
        let answer = WalkFiles::new(&walk, &QuietKit).file_source(file).fill(
            relation,
            &whole_demand(relation),
            &mut words,
            &mut sink,
        );
        assert!(matches!(answer, FactAnswer::Answered(_)));
        let abs = words.intern(TextBytes::from(b"abs".as_slice()));
        let key = CellWord::from(u64::from(u32::from(abs)));
        let [symbols, kinds, scopes, major, minor, files] = sink.columns.as_slice() else {
            panic!("expected six implicit symbol columns");
        };
        let mut matches = symbols.iter().enumerate().filter(|(_, cell)| **cell == key);
        let Some((index, _)) = matches.next() else {
            panic!("missing abs builtin");
        };
        assert_eq!(matches.next(), None, "duplicate abs builtin");
        let builtin = words.intern(TextBytes::from(b"builtin".as_slice()));
        let scope = CellsService.node_id(FileId::from(0_u32), Position::from(0_u32));
        assert_eq!(
            kinds.get(index),
            Some(&CellWord::from(u64::from(u32::from(builtin))))
        );
        assert_eq!(scopes.get(index), Some(&CellWord::from(u64::from(scope))));
        assert_eq!(major.get(index), Some(&CellWord::from(3_u64)));
        assert_eq!(minor.get(index), Some(&CellWord::from(0_u64)));
        assert_eq!(files.get(index), Some(&CellWord::from(0_u64)));
        assert_eq!(file.built, before);
    });
    assert_eq!(names.abs.load(Ordering::Relaxed), 1);
}

/// The same model name can have different word ids in different demand dictionaries.
fn check_selected_names() {
    let names = ObservedNames::default();
    let walk = crate::build_walk(
        crate::settings::parser_settings::value::PythonParserSettings::default(),
        QuietKit,
        names.clone(),
        ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
    );
    let mut keys = Vec::new();
    with_parsed(&walk, "x = 'named'\ny = x\n", |file| {
        let sources = WalkFiles::new(&walk, &QuietKit);
        let mut facts = sources.file_source(file);
        let before_syntax = names.interns.load(Ordering::Relaxed);
        let mut initial_interns = None;
        for prefix in [None, Some(b"other".as_slice())] {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            if let Some(prefix) = prefix {
                let _other = words.intern(TextBytes::from(prefix));
            }
            // The syntax reader prepares the same name table later consumed by the
            // binding reader, even when the syntax relation runs first.
            let mut assignments = ColumnSink::default();
            let prepared = facts.fill(
                Relation::Assigns,
                &whole_demand(Relation::Assigns),
                &mut words,
                &mut assignments,
            );
            assert!(matches!(prepared, FactAnswer::Answered(_)));
            assert_eq!(assignments.columns.first().map(Vec::len), Some(1));
            let prepared_interns = names.interns.load(Ordering::Relaxed);
            if let Some(initial) = initial_interns {
                assert_eq!(
                    prepared_interns, initial,
                    "a new dictionary should reuse the file model"
                );
            } else {
                assert!(prepared_interns > before_syntax);
                initial_interns = Some(prepared_interns);
            }
            let mut whole = ColumnSink::default();
            let relation = Relation::BindingRead;
            let before = names.writes.load(Ordering::Relaxed);
            let finds = names.finds.load(Ordering::Relaxed);
            let success = facts.fill(relation, &whole_demand(relation), &mut words, &mut whole);
            assert!(matches!(success, FactAnswer::Answered(_)));
            let Some([key]) = whole.columns.get(1).map(Vec::as_slice) else {
                panic!("expected one name read from the complete file");
            };
            assert_eq!(
                names.interns.load(Ordering::Relaxed),
                prepared_interns,
                "whole binding read rebuilt names"
            );
            assert_eq!(names.finds.load(Ordering::Relaxed), finds);
            let written = names.writes.load(Ordering::Relaxed);
            assert!(written > before);
            keys.push(*key);
            let mut keyed = ColumnSink::default();
            let demand = Demand::Key {
                column: ColumnNumber::from(1_u32),
                key: *key,
            };
            assert_eq!(
                facts.fill(relation, &demand, &mut words, &mut keyed),
                FactAnswer::Answered(FillExtent::Asked)
            );
            assert_eq!(
                names.interns.load(Ordering::Relaxed),
                prepared_interns,
                "keyed binding read rebuilt names"
            );
            assert_eq!(keyed.columns, whole.columns);
            assert!(names.writes.load(Ordering::Relaxed) > written);
            assert!(names.finds.load(Ordering::Relaxed) > finds);
        }
    });
    let [first, second] = keys.as_slice() else {
        panic!("expected two demand dictionaries");
    };
    assert_ne!(first, second);
}

type Input = &'static str;
type Value = usize;
type Failure = ();

/// Case rows checking keyed `scope_rows_of` lookup on the module root.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("module_root_key_emits_one_scope_row"),
    word: Word::Succeeds,
    input: || "def f():\n    return 1\n",
    expect: Expect::Value(1_usize),
}];

/// Queries `KeyedRowsService::scope_rows_of` for the module scope key.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut count = 0_usize;
    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let file_id = view.semantics(ModelPart::Lexical).file;
        let key = CellWord::from(u64::from(
            CellsService.node_id(file_id, Position::from(0_u32)),
        ));
        let mut sink = KeyedSink::<ScopeRow>(Vec::new());
        crate::semantic_rows(
            crate::model_builder(QuietKit),
            crate::lexical_facts(
                crate::model_builder(QuietKit),
                crate::model_names(&QuietKit),
                QuietKit,
            ),
            crate::model_names(&QuietKit),
            ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
            QuietKit,
        )
        .scope_rows_of((&mut *view).into(), key, &mut sink);
        count = sink.0.len();
    });
    count
}

#[test]
fn succeeds() {
    check_selected_diagnostics();
    check_selected_names();
    check_selected_projection_names();
    syntax_only_reads();
    annotation_cells();
    check_selected_builtin();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    viewed(
        &mut ModelFixture::new(&ryo_language::FileTreeFactory::new(QuietKit)),
        "x = 1\ny = x\n",
        FileId::from(0_u32),
        &mut |view| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(QuietKit),
                &FrozenDictionary::default(),
            );
            let key = |id: ryo_language::TextId| CellWord::from(u64::from(u32::from(id)));
            let valid = key(words.intern(TextBytes::from(b"x".as_slice())));
            let invalid = key(words.intern(TextBytes::from(b"x\xff".as_slice())));
            let reader = crate::semantic_rows(
                crate::model_builder(QuietKit),
                crate::lexical_facts(
                    crate::model_builder(QuietKit),
                    crate::model_names(&QuietKit),
                    QuietKit,
                ),
                crate::model_names(&QuietKit),
                ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
                QuietKit,
            );
            for (text, expected) in [(invalid, 0), (CellWord::from(u64::MAX), 0), (valid, 1)] {
                let mut rows = KeyedSink::<BindingReadRow>(Vec::new());
                reader.binding_read_rows_of((&mut *view).into(), &mut words, text, &mut rows);
                assert_eq!(rows.0.len(), expected);
            }
        },
    );
}

/// Observe the parser diagnostics through the injected projection.
struct ObservedDiagnostics<D> {
    /// Number of dispatches from the real syntax-error filler.
    calls: Arc<AtomicUsize>,
    /// Real diagnostic projection with the fixture recorder.
    inner: D,
}

impl<D: ryo_language::DiagnosticRows> ryo_language::DiagnosticRows for ObservedDiagnostics<D> {
    fn write_diagnostics(
        &self,
        tree: &ryo_language::FileTree<impl Instruments>,
        file: FileId,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<ryo_language::SyntaxErrorRow>,
    ) {
        let _before = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.write_diagnostics(tree, file, words, rows);
    }
}

/// A malformed module reaches the selected writer without requesting the semantic model.
fn check_selected_diagnostics() {
    let calls = Arc::new(AtomicUsize::new(0));
    let walk = crate::build_walk(
        crate::settings::parser_settings::value::PythonParserSettings::default(),
        QuietKit,
        crate::model_names(&QuietKit),
        ObservedDiagnostics {
            calls: Arc::clone(&calls),
            inner: ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
        },
    );
    with_parsed(&walk, "x =\n", |file| {
        let before = file.built;
        let mut words = crate::fixtures::walking::walk_words(&walk).expect("fixed vocabulary");
        let mut sink = ColumnSink::default();
        let relation = Relation::SyntaxError;
        let answer = WalkFiles::new(&walk, &QuietKit).file_source(file).fill(
            relation,
            &whole_demand(relation),
            &mut words,
            &mut sink,
        );
        assert_eq!(answer, FactAnswer::Answered(FillExtent::Asked));
        assert!(sink.columns.first().is_some_and(|ids| !ids.is_empty()));
        assert_eq!(file.built, before);
    });
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

/// Exercise the actual walk and row dispatch, including expanded string annotations.
fn check_selected_projection_names() {
    use crate::fixtures::contract::{SampleText, read_relation};
    let names = ObservedNames::default();
    let walk = crate::build_walk(
        crate::settings::parser_settings::value::PythonParserSettings::default(),
        QuietKit,
        names.clone(),
        ryo_language::DiagnosticRowsService::new(CellsService, QuietKit),
    );
    let language = ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: crate::build_project(QuietKit),
        manifests: crate::inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: ryo_language::DictionaryFactory::new(QuietKit),
        instruments: QuietKit,
    )
    .expect("linked Python provider");
    for (relation, label) in [
        (Relation::FormatSpecification, "brace-string"),
        (Relation::FormatSpecification, "fstring"),
        (Relation::FormatParse, "decoded-string"),
        (Relation::FormatField, "positional"),
        (Relation::RawFormatField, "positional"),
        (Relation::RawFormatSegment, "percent-string"),
        (Relation::LiteralExpressionParse, "python-string-annotation"),
        (Relation::EmbeddedExpression, "deferred-type-expression"),
        (Relation::TokenLink, "next-token"),
        (Relation::CompilerFeature, "python.future-annotations"),
        (Relation::Parameter, "positional-or-keyword"),
        (Relation::AnnotationEvaluation, "postponed"),
    ] {
        names.fixed.lock().expect("fixed labels").clear();
        let read = read_relation(
            &language,
            QuietKit,
            ryo_language::SourcePath::from("input.py"),
            SampleText("from __future__ import annotations\nx: 'Widget'\nname = '%s' % value\ns = '{:>4}'.format(x)\nt = f'{x:>6}'\ndef show(value: int): pass\n"),
            relation,
        )
        .expect("syntax rows");
        assert!(read.rows > 0, "empty {relation:?}");
        let fixed = names.fixed.lock().expect("fixed labels");
        assert!(
            fixed.contains(&label),
            "{relation:?} skipped {label:?} in {fixed:?}"
        );
    }
}

/// Physical layout readers must not trigger semantic passes.
fn syntax_only_reads() {
    let walk = crate::fixtures::contracts::walk();
    with_parsed(&walk, "f(x) # call\n", |file| {
        let before = file.built;
        let mut words = crate::fixtures::walking::walk_words(&walk).expect("fixed vocabulary");
        for relation in [
            Relation::Comment,
            Relation::TokenLink,
            Relation::SourceLocation,
        ] {
            let mut sink = ColumnSink::default();
            let answer = WalkFiles::new(&walk, &QuietKit).file_source(file).fill(
                relation,
                &whole_demand(relation),
                &mut words,
                &mut sink,
            );
            assert_eq!(answer, FactAnswer::Answered(FillExtent::Asked));
            assert!(sink.columns.first().is_some_and(|ids| !ids.is_empty()));
            assert_eq!(file.built, before, "{relation:?}");
        }
    });
}

/// One quoted annotation has one host and one embedded root. Both relations must agree on their cells.
fn annotation_cells() {
    use crate::domain::{
        extras::types::Extra, nodes::types::Node, syntax::types::Kind, tokens::types::Token,
    };
    use ryo_language::TreeRead as _;
    let walk = crate::fixtures::contracts::walk();
    with_parsed(&walk, "x: 'Widget'\n", |file| {
        let [segment] = file.ast.segments.as_slice() else {
            panic!("expected one embedded annotation")
        };
        let root = CellWord::from(u64::from(CellsService.node_id(file.file_id, segment.root)));
        let host = CellWord::from(u64::from(CellsService.node_id(file.file_id, segment.host)));
        let mut words = crate::fixtures::walking::walk_words(&walk).expect("fixed vocabulary");
        let before = file.built;
        // The native annotation comprises the string, its literal part and its physical token.
        let positions = [3_u32, 4, 8].map(Position::from);
        let carriers = (0..u32::from(segment.root))
            .map(Position::from)
            .filter(|&id| file.table.span_of(id) == file.table.span_of(segment.host));
        assert!(
            carriers.eq(positions),
            "only the three native rows share the host span"
        );
        assert_eq!(
            positions.map(|id| crate::domain::syntax::service::kind_of(file.table.kind_of(id))),
            [
                Kind::Node(Node::Constant),
                Kind::Extra(Extra::StringPart),
                Kind::Token(Token::String)
            ]
        );
        let native =
            positions.map(|id| CellWord::from(u64::from(CellsService.node_id(file.file_id, id))));
        assert_eq!(native.first(), Some(&host));
        for (relation, ids, roots) in [
            (Relation::EmbeddedExpression, &[root][..], &[host][..]),
            (
                Relation::AnnotationEvaluation,
                native.as_slice(),
                &[host; 3][..],
            ),
        ] {
            let mut sink = ColumnSink::default();
            let answer = WalkFiles::new(&walk, &QuietKit).file_source(file).fill(
                relation,
                &whole_demand(relation),
                &mut words,
                &mut sink,
            );
            assert_eq!(answer, FactAnswer::Answered(FillExtent::Asked));
            let [first, second, ..] = sink.columns.as_slice() else {
                panic!("missing identity columns")
            };
            assert_eq!(first.as_slice(), ids, "{relation:?}");
            assert_eq!(second.as_slice(), roots, "{relation:?}");
            assert_eq!(file.built, before);
        }
    });
}
