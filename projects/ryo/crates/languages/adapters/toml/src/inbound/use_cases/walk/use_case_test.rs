//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.

use super::fixtures::{
    CountingKit, FillProbe, FillSummary, UnsupportedNamedVisitor, all_columns, failing_walk,
    failing_walk_with,
};
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::TomlScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kinds};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::walk;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::Connected as _;
use ryo_language::FileSources as _;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Count, Coverage, Demand, FactAnswer, FieldRequest, FileId,
    FileRelation, FillExtent, Fillers, Flag, LanguageNaming, NoteRequest, Recognition, Relation,
    SourcePath, TextCarriage, WalkError, WalkRequest,
};
use std::sync::atomic::Ordering;

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// Verifies `KIND_COUNT` equals TOML's fixed 32 grammar kinds (7 nodes + 24 tokens + 1 extra).
    KindCount,
    /// Verifies tokens and error carry text while nodes omit it.
    Spells,
    /// Verifies `.toml` and lock files are recognized under both `Detected` and `Named`, while other files are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 14 columns of `entry` and answers `Answered(Asked)`.
    DemandColumns,
    /// The entry fill calls the provider-selected document traversal.
    SelectedDocuments,
    /// Verifies `Demand::Exists` fills `entry` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting any named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies `walk` declines non-TOML paths with `WalkError::Unsupported`.
    WalkDeclinesOther,
    /// Verifies `WalkError::Library` propagates when the syntax port fails.
    LibraryError,
    /// Verifies `toml.walk.syntax` instrument span is closed even when syntax reading returns `Err`.
    ErrorClosesSpan,
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = WalkError;

/// Table of `walk` behavioral cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_language_s_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value("32"),
    },
    Case {
        name: CaseName("tokens_and_extras_spell_text_while_nodes_do_not"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,carries,omitted"),
    },
    Case {
        name: CaseName("toml_and_lock_paths_are_recognized_under_detected_and_named"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("reads,reads,reads,declines,declines"),
    },
    Case {
        name: CaseName("token_link_and_annotation_evaluation_are_absent_not_yet_read"),
        word: Word::Succeeds,
        input: || Given::CoverageAbsent,
        expect: Expect::Value("absent,absent"),
    },
    Case {
        name: CaseName("demand_columns_fills_all_columns_and_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandColumns,
        expect: Expect::Value("asked,14,1"),
    },
    Case {
        name: CaseName("entry_fill_reaches_the_selected_document_reader"),
        word: Word::Succeeds,
        input: || Given::SelectedDocuments,
        expect: Expect::Value("asked,2,1,2"),
    },
    Case {
        name: CaseName("demand_exists_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandExists,
        expect: Expect::Value("asked,14,1"),
    },
    Case {
        name: CaseName("any_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_declines_non_toml_path_with_unsupported"),
        word: Word::Refuses,
        input: || Given::WalkDeclinesOther,
        expect: Expect::Refusal(|err| selects(Matched(matches!(err, WalkError::Unsupported)))),
    },
    Case {
        name: CaseName("a_failing_syntax_port_propagates_library_error"),
        word: Word::Refuses,
        input: || Given::LibraryError,
        expect: Expect::Refusal(|err| selects(Matched(matches!(err, WalkError::Library)))),
    },
    Case {
        name: CaseName("a_failing_syntax_port_still_closes_the_walk_syntax_span"),
        word: Word::Succeeds,
        input: || Given::ErrorClosesSpan,
        expect: Expect::Value("balanced"),
    },
];

/// Runs `spells` for a concrete `Fillers` implementation.
fn spells_for<W>(walk: &W, kind: ryo_language::KindBits) -> TextCarriage
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit> + Fillers,
{
    walk.spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
fn coverage_for<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit> + Fillers,
{
    walk.coverage(relation)
}

/// Reads `KIND_COUNT` for a concrete `WalkUseCase`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkUseCase,
{
    usize::from(W::KIND_COUNT)
}

/// Probes an unsupported named relation request against `instance`.
fn probe_unsupported_named<W>(
    instance: &W,
    unknown: FileRelation,
) -> Result<&'static str, WalkError>
where
    W: WalkUseCase<Instruments = crate::fixtures::contract::QuietKit, Scratch = TomlScratch>,
{
    let request = WalkRequest {
        path: SourcePath::from("Cargo.toml"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"name = \"demo\"\n".as_slice()),
        fields: FieldRequest::Wanted,
    };
    let mut scratch = TomlScratch::default();
    let mut file_tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
    let mut visitor = UnsupportedNamedVisitor {
        unknown,
        unsupported: Flag::Lowered,
    };
    instance.walk(
        request,
        &mut tree,
        &mut scratch,
        &mut ryo_language::WalkFiles::new(instance, &crate::fixtures::contract::QuietKit)
            .bind(&mut visitor),
    )?;
    if visitor.unsupported == Flag::Raised {
        Ok("unsupported")
    } else {
        Ok("unexpected")
    }
}

/// Classifies a `FillSummary` into a static label.
fn classify_fill(summary: &FillSummary) -> &'static str {
    match (
        &summary.answer,
        usize::from(summary.columns),
        usize::from(summary.rows),
    ) {
        (FactAnswer::Answered(FillExtent::Asked), 14, 1) => "asked,14,1",
        _ => "unexpected",
    }
}

/// Verifies a failing syntax port still closes its `toml.walk.syntax` instrument span.
fn probe_error_closes_span() -> &'static str {
    let kit = CountingKit::default();
    let bad = failing_walk_with(kit.clone());
    let result = FillProbe::new(&bad, kit.clone()).fill(
        SourcePath::from("Cargo.toml"),
        SyntaxSource(b"a = 1\n"),
        Relation::Entry,
        all_columns(Count::from(14_usize)),
    );
    let enters = kit.enters.load(Ordering::Relaxed);
    let leaves = kit.leaves.load(Ordering::Relaxed);
    if matches!(result, Err(WalkError::Library)) && enters == 1 && leaves == 1 {
        "balanced"
    } else {
        "unbalanced"
    }
}

/// Checks file recognition for `.toml`, lock files, and non-TOML paths.
fn probe_recognition(instance: &impl WalkUseCase) -> &'static str {
    let toml_det = instance.recognizes(SourcePath::from("Cargo.toml"));
    let lock_det = instance.recognizes(SourcePath::from("Cargo.lock"));
    let pyproject = instance.recognizes(SourcePath::from("pyproject.toml"));
    let rs_det = instance.recognizes(SourcePath::from("src/lib.rs"));
    let txt_det = instance.recognizes(SourcePath::from("README.md"));
    match (toml_det, lock_det, pyproject, rs_det, txt_det) {
        (
            Recognition::Reads,
            Recognition::Reads,
            Recognition::Reads,
            Recognition::Declines,
            Recognition::Declines,
        ) => "reads,reads,reads,declines,declines",
        _ => "unexpected",
    }
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = walk();
    match given {
        Given::KindCount if kind_count_of(&instance) == 32 && kinds().count() == 32 => Ok("32"),
        Given::KindCount => Ok("mismatch"),
        Given::Spells => {
            let tok = spells_for(&instance, kind_bits(Kind::Token(Token::UnquotedKey)));
            let err = spells_for(&instance, kind_bits(Kind::Extra(Extra::Error)));
            let node = spells_for(&instance, kind_bits(Kind::Node(Node::Keyval)));
            let label = match (tok, err, node) {
                (TextCarriage::Carries, TextCarriage::Carries, TextCarriage::Omitted) => {
                    "carries,carries,omitted"
                }
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::Recognition => Ok(probe_recognition(&instance)),
        Given::CoverageAbsent => {
            let token_link = coverage_for(&instance, Relation::TokenLink);
            let eval = coverage_for(&instance, Relation::AnnotationEvaluation);
            let label = match (token_link, eval) {
                (
                    Coverage::Absent(AbsenceCause::NotYetRead),
                    Coverage::Absent(AbsenceCause::NotYetRead),
                ) => "absent,absent",
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::SelectedDocuments => probe_selected_documents(),
        Given::DemandColumns => {
            let summary = FillProbe::new(&instance, crate::fixtures::contract::QuietKit).fill(
                SourcePath::from("sample.toml"),
                SyntaxSource(b"alpha = 1\n"),
                Relation::Entry,
                all_columns(Count::from(14_usize)),
            )?;
            Ok(classify_fill(&summary))
        }
        Given::DemandExists => {
            let summary = FillProbe::new(&instance, crate::fixtures::contract::QuietKit).fill(
                SourcePath::from("sample.toml"),
                SyntaxSource(b"alpha = 1\n"),
                Relation::Entry,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: ryo_language::name_ref_literal(b"not-a-toml-relation"),
                columns: &[],
            },
        ),
        Given::WalkDeclinesOther => {
            let linked = crate::linked(crate::fixtures::contract::QuietKit)
                .map_err(|_err| WalkError::Library)?;
            let mut reader = linked.walk().open();
            let (mut tree, mut symbols) = (
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                    crate::fixtures::contract::QuietKit,
                )),
                ryo_language::Symbols::default(),
            );
            reader.visit(
                ryo_language::VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("src/lib.rs"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(b"fn f() {}".as_slice()),
                        fields: FieldRequest::Wanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: ryo_language::WordRequest::Unwanted,
                },
                &mut tree,
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok("unexpected")
        }
        Given::LibraryError => {
            let bad = failing_walk();
            drop(
                FillProbe::new(&bad, crate::fixtures::contract::QuietKit).fill(
                    SourcePath::from("Cargo.toml"),
                    SyntaxSource(b"a = 1\n"),
                    Relation::Entry,
                    all_columns(Count::from(14_usize)),
                )?,
            );
            Ok("unexpected")
        }
        Given::ErrorClosesSpan => Ok(probe_error_closes_span()),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

/// Observe real relation dispatch through a replacement reader.
fn probe_selected_documents() -> Result<&'static str, WalkError> {
    use crate::fixtures::contract::QuietKit;
    use crate::fixtures::contracts::{CountedReader, view};
    use crate::outbound::syntax::fixtures::contract::tree_of;
    use ryo_language::{Position, TreeRead as _};
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let documents = CountedReader {
        reader: crate::domain::documents::service::DocumentsService::new(QuietKit, view()),
        calls: std::sync::Arc::clone(&calls),
    };
    let decoded = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let recorder = CountedReader {
        reader: view(),
        calls: std::sync::Arc::clone(&decoded),
    };
    let grammar = crate::fixtures::contracts::ObservedGrammar {
        reader: crate::fixtures::contracts::grammar(),
    };
    let source_reader = ryo_language::SourceTextService::owned(QuietKit);
    let syntax = |kit, selected| {
        crate::outbound::syntax::composition::build_parser(kit, recorder, selected, source_reader)
    };
    let diagnostics =
        ryo_language::DiagnosticRowsService::new(ryo_language::CellsService, QuietKit);
    let instance = crate::compose_walk(
        QuietKit,
        view(),
        documents,
        syntax,
        diagnostics,
        grammar.clone(),
    );
    check_selected_vocabulary(&grammar, &instance.vocabulary());
    let summary = FillProbe::new(&instance, QuietKit).fill(
        SourcePath::from("sample.toml"),
        SyntaxSource(b"alpha = 'one'\nbeta = 'two'\n"),
        Relation::Entry,
        all_columns(Count::from(14_usize)),
    )?;
    let decoded_values = decoded.load(Ordering::Relaxed);
    let document_calls = calls.load(Ordering::Relaxed);

    // Verify the stored codes, including the document opened before the first parser event.
    let tree = tree_of(&instance.ports.syntax, b"k='v'");
    assert_eq!(usize::from(tree.element_count()), 6);
    let actual = (0_u32..6)
        .map(|raw| {
            let at = Position::from(raw);
            (
                crate::domain::syntax::service::kind_of(tree.kind_of(at)),
                u16::from(tree.field_of(at)),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            (Kind::Node(Node::Toml), 3),
            (Kind::Node(Node::Keyval), 3),
            (Kind::Node(Node::Key), 2),
            (Kind::Token(Token::UnquotedKey), 0),
            (Kind::Token(Token::KeyvalSep), 3),
            (Kind::Token(Token::LiteralString), 1),
        ]
    );
    // The same classifier excludes the integer from the tree's value roles and the relation.
    let source = b"k=[1,'v']";
    let array = tree_of(&instance.ports.syntax, source);
    let codes = |kind| {
        array
            .ids_of_kind(kind_bits(kind))
            .iter()
            .map(|at| u16::from(array.field_of(*at)))
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(Kind::Node(Node::Array)), [1]);
    assert_eq!(codes(Kind::Token(Token::Integer)), [3]);
    assert_eq!(codes(Kind::Token(Token::LiteralString)), [1]);
    let elements = FillProbe::new(&instance, QuietKit).fill(
        SourcePath::from("sample.toml"),
        SyntaxSource(source),
        Relation::SequenceElement,
        all_columns(Count::from(
            <ryo_language::SequenceElement as ryo_language::RelationsItem>::columns().len(),
        )),
    )?;
    assert_eq!(elements.answer, FactAnswer::Answered(FillExtent::Asked));
    assert_eq!(usize::from(elements.rows), 1);
    Ok(
        match (
            summary.answer,
            usize::from(summary.rows),
            document_calls,
            decoded_values,
        ) {
            (FactAnswer::Answered(FillExtent::Asked), 2, 1, 2) => "asked,2,1,2",
            _ => "unexpected",
        },
    )
}

/// Check the production replay oracle and the alternate grammar against their respective walks.
fn check_selected_vocabulary<G>(grammar: &G, actual: &ryo_language::WalkVocabulary)
where
    G: crate::domain::syntax::interface::Vocabulary + Clone,
{
    use crate::domain::syntax::interface::WalkNames as _;
    use crate::fixtures::contract::QuietKit;
    let vocabulary = super::service::TomlVocabularyService::new(QuietKit, grammar.clone());
    let names = vocabulary.vocabulary();
    assert_eq!(
        names.fields.0,
        ["simple-key", "selected-value", "key", "none"].map(ryo_language::NameText::from)
    );
    assert_eq!(actual, &names);
    crate::fixtures::contracts::check_field_codes(grammar, &names.fields);
    let standard = crate::fixtures::contracts::grammar();
    let canonical =
        super::service::TomlVocabularyService::new(QuietKit, standard.clone()).vocabulary();
    assert_eq!(walk().vocabulary(), canonical);
    crate::fixtures::contracts::check_field_codes(&standard, &canonical.fields);
    crate::fixtures::contracts::check_production_fields(&canonical.fields);
    assert_eq!(names.kinds.0.len(), kinds().count());
    for kind in kinds() {
        let code = usize::from(u16::from(kind_bits(kind)));
        assert_eq!(
            names.kinds.0.get(code),
            Some(&crate::domain::syntax::service::kind_name(kind))
        );
    }
    assert_eq!(
        vocabulary.spells(kind_bits(Kind::Token(Token::Integer))),
        TextCarriage::Carries
    );
}
