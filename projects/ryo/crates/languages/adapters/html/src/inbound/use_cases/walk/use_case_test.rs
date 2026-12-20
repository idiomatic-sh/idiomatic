//! Behavioral tests for the HTML `walk` use case: vocabulary, kind/field numbering, recognition,
//! coverage, demand handling (`Columns` and `Exists`), unsupported named relations, and error
//! propagation with balanced instrumentation spans.
use super::fixtures;
use super::fixtures::{CountingKit, FillProbe, FillSummary, UnsupportedNamedVisitor};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::observe::Observe as _;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::KindBits;
use ryo_language::NameRef;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use std::sync::atomic::Ordering;
use strum::IntoEnumIterator as _;

/// Scenarios exercised against `WalkUseCase` and `FillersServicePort`.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
    /// Verifies `KIND_COUNT` equals HTML's fixed 21 grammar kinds (15 nodes + 5 tokens + 1 extra).
    KindCount,
    /// Verifies vocabulary names every kind and field at its exact numeric code.
    Vocabulary,
    /// Verifies `linked()` hands the engine its numbered visit.
    LinkedNumbered,
    /// Verifies token and property leaf kinds carry text while container nodes omit it.
    Spells,
    /// Verifies `.html`/`.htm` files are recognized while other paths are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 5 columns of `comment` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills `comment` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting any named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies `linked` declines non-HTML paths under `LanguageNaming::Detected` with `WalkError::Unsupported`.
    WalkDeclinesOtherPath,
    /// Verifies `WalkError::Library` propagates when the syntax port fails.
    LibraryError,
    /// Verifies `html.walk.syntax` instrument span is closed even when syntax reading returns `Err`.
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
        name: CaseName("the_walk_uses_the_injected_recognition_policy"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition,
        expect: Expect::Value("declines,reads"),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_languages_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value("21"),
    },
    Case {
        name: CaseName("the_walk_names_each_kind_and_each_field_at_its_code"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value("aligned"),
    },
    Case {
        name: CaseName("the_linked_provider_hands_the_engine_its_numbered_visit"),
        word: Word::Succeeds,
        input: || Given::LinkedNumbered,
        expect: Expect::Value("opened"),
    },
    Case {
        name: CaseName("tokens_and_property_leaves_spell_text_and_containers_do_not"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,carries,omitted"),
    },
    Case {
        name: CaseName("html_paths_are_recognized_and_other_paths_are_not"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("reads,reads,declines"),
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
        expect: Expect::Value("asked,5,1"),
    },
    Case {
        name: CaseName("demand_exists_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandExists,
        expect: Expect::Value("asked,5,1"),
    },
    Case {
        name: CaseName("an_unknown_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_declines_other_path_under_detected_with_unsupported"),
        word: Word::Refuses,
        input: || Given::WalkDeclinesOtherPath,
        expect: Expect::Refusal(|err| {
            cases::selects(Matched(matches!(err, WalkError::Unsupported)))
        }),
    },
    Case {
        name: CaseName("a_failing_syntax_port_propagates_library_error"),
        word: Word::Refuses,
        input: || Given::LibraryError,
        expect: Expect::Refusal(|err| cases::selects(Matched(matches!(err, WalkError::Library)))),
    },
    Case {
        name: CaseName("a_failing_syntax_port_still_closes_the_walk_syntax_span"),
        word: Word::Succeeds,
        input: || Given::ErrorClosesSpan,
        expect: Expect::Value("balanced"),
    },
];

/// Runs `spells` for a concrete `FillersServicePort` implementation.
fn spells_for<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.spells(kind)
}

/// Runs `vocabulary` for a concrete `FillersServicePort` implementation.
fn vocabulary_for<W>(walk: &W) -> WalkVocabulary
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.vocabulary()
}

/// Runs `coverage` for a concrete `FillersServicePort` implementation.
fn coverage_for<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.coverage(relation)
}

/// Reads `KIND_COUNT` for a concrete `WalkProviderServicePort`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkProviderServicePort,
{
    usize::from(W::KIND_COUNT)
}

/// Probes an unsupported named relation request against `instance`.
fn probe_unsupported_named<W>(
    instance: &W,
    unknown: FileRelation,
) -> Result<&'static str, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.html"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"<p>hi</p>".as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut scratch = instance.parser_scratch();
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let tree = TreeRead::writer(&mut file_tree, W::KIND_COUNT);
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown,
        unsupported: Flag::Lowered,
    };
    W::UseCase::from((instance, tree, &mut scratch, &mut visitor)).walk(request)?;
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
        (FactAnswer::Answered(FillExtent::Asked), 5, 1) => "asked,5,1",
        _ => "unexpected",
    }
}

/// Verifies that the numbered walk wrapper refuses non-HTML paths under `LanguageNaming::Detected`.
fn probe_declines_other_path() -> Result<&'static str, WalkError> {
    let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
    let mut reader = linked.as_ref().walk.as_ref().open();
    let mut symbols = Symbols::default();
    reader.visit(
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("lib.rs"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"<p>hi</p>".as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut symbols,
        &mut |_, _| {},
    )?;
    Ok("unexpected")
}

/// Verifies a failing syntax port still closes its `html.walk.syntax` instrument span.
fn probe_error_closes_span() -> &'static str {
    let kit = CountingKit::default();
    let bad = fixtures::failing_walk_with(kit.clone());
    let storage = CountingKit::default();
    let result = FillProbe::new(
        &bad,
        storage.clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone())),
    )
    .fill(
        SourcePath::from("sample.html"),
        ByteSlice::from(b"<!-- hi -->".as_slice()),
        Relation::Comment,
        fixtures::all_columns(Count::from(5_usize)),
    );
    let enters = kit.enters.load(Ordering::Relaxed);
    let leaves = kit.leaves.load(Ordering::Relaxed);
    if matches!(result, Err(WalkError::Library))
        && enters == 1
        && leaves == 1
        && storage.enters.load(Ordering::Relaxed) == 1
        && storage.leaves.load(Ordering::Relaxed) == 1
    {
        "balanced"
    } else {
        "unbalanced"
    }
}

/// Checks that `vocabulary` names every kind and field at its numeric code.
fn probe_vocabulary<W>(instance: &W) -> &'static str
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    let vocab = vocabulary_for(instance);
    let kinds_ok = syntax_types::kinds().all(|kind| {
        syntax_types::kind_of(syntax_types::kind_bits(kind)) == kind
            && vocab
                .kinds
                .0
                .get(usize::from(u16::from(syntax_types::kind_bits(kind))))
                == Some(&syntax_types::kind_name(kind))
    });
    let fields_ok = Field::iter().all(|field| {
        vocab
            .fields
            .0
            .get(usize::from(u16::from(FieldCode::from(field))))
            == Some(&NameText::from(field))
    });
    if kinds_ok && fields_ok {
        "aligned"
    } else {
        "mismatch"
    }
}

/// Checks path recognition across `.html`, `.htm`, and non-HTML paths.
fn probe_recognition<W>(instance: &W) -> &'static str
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let html = instance.recognizes(SourcePath::from("index.html"));
    let htm = instance.recognizes(SourcePath::from("index.htm"));
    let rs = instance.recognizes(SourcePath::from("lib.rs"));
    match (html, htm, rs) {
        (Recognition::Reads, Recognition::Reads, Recognition::Declines) => "reads,reads,declines",
        _ => "unexpected",
    }
}

/// Compare native selection and the injected policy on the same path.
fn probe_selected(instance: &impl WalkProviderServicePort) -> &'static str {
    let path = SourcePath::from("selected.probe");
    match (
        instance.recognizes(path),
        contracts::selected_walk().recognizes(path),
    ) {
        (Recognition::Declines, Recognition::Reads) => "declines,reads",
        _ => "unexpected recognition",
    }
}

fn probe_demand_columns() -> Result<&'static str, WalkError> {
    let kit = CountingKit {
        selected: Some("html.walk.finished".into()),
        ..CountingKit::default()
    };
    let summary = FillProbe::new(
        &contracts::worker(kit.clone(), kit.clone()),
        kit.clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone())),
    )
    .fill(
        SourcePath::from("sample.html"),
        ByteSlice::from(b"<!-- note -->".as_slice()),
        Relation::Comment,
        fixtures::all_columns(Count::from(5_usize)),
    )?;
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    Ok(classify_fill(&summary))
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    match given {
        Given::SelectedRecognition => Ok(probe_selected(&instance)),
        Given::KindCount => Ok(
            if kind_count_of(&instance) == 21 && syntax_types::kinds().count() == 21 {
                "21"
            } else {
                "mismatch"
            },
        ),
        Given::Vocabulary => Ok(probe_vocabulary(&instance)),
        Given::LinkedNumbered => {
            let Ok(linked) = contracts::linked() else {
                return Ok("link-failed");
            };
            let _reader = linked.as_ref().walk.as_ref().open();
            Ok("opened")
        }
        Given::Spells => {
            let tok = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::Characters)),
            );
            let prop = spells_for(&instance, syntax_types::kind_bits(Kind::Node(Node::Name)));
            let elem = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Node(Node::Element)),
            );
            Ok(match (tok, prop, elem) {
                (TextCarriage::Carries, TextCarriage::Carries, TextCarriage::Omitted) => {
                    "carries,carries,omitted"
                }
                _ => "unexpected",
            })
        }
        Given::Recognition => Ok(probe_recognition(&instance)),
        Given::CoverageAbsent => {
            let token_link = coverage_for(&instance, Relation::TokenLink);
            let eval = coverage_for(&instance, Relation::AnnotationEvaluation);
            Ok(match (token_link, eval) {
                (
                    Coverage::Absent(AbsenceCause::NotYetRead),
                    Coverage::Absent(AbsenceCause::NotYetRead),
                ) => "absent,absent",
                _ => "unexpected",
            })
        }
        Given::DemandColumns => probe_demand_columns(),
        Given::DemandExists => {
            let summary = FillProbe::new(
                &instance,
                QuietKit,
                FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
            )
            .fill(
                SourcePath::from("sample.html"),
                ByteSlice::from(b"<!-- note -->".as_slice()),
                Relation::Comment,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: NameRef::literal("not-an-html-relation"),
                columns: &[],
            },
        ),
        Given::WalkDeclinesOtherPath => probe_declines_other_path(),
        Given::LibraryError => {
            let bad = fixtures::failing_walk();
            drop(
                FillProbe::new(
                    &bad,
                    QuietKit,
                    FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
                )
                .fill(
                    SourcePath::from("sample.html"),
                    ByteSlice::from(b"<!-- note -->".as_slice()),
                    Relation::Comment,
                    fixtures::all_columns(Count::from(5_usize)),
                )?,
            );
            Ok("unexpected")
        }
        Given::ErrorClosesSpan => Ok(probe_error_closes_span()),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
