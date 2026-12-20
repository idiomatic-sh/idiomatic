//! Behavioral tests for the `walk` use case: kind count, vocabulary alignment, recognition,
//! demand handling (`Columns` and `Exists`), unsupported named relations, and linked numbered visits.
use super::fixtures;
use super::fixtures::{FillProbe, FillSummary, UnsupportedNamedVisitor};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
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
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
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
use strum::IntoEnumIterator as _;

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
    /// Verifies `KIND_COUNT` equals Markdown's fixed 43 grammar kinds (25 nodes + 4 tokens + 14 extras).
    KindCount,
    /// Verifies every kind and field code round-trips through `vocabulary()`.
    Vocabulary,
    /// Verifies `linked()` hands out a working numbered reader.
    LinkedNumbered,
    /// Verifies leaf kinds carry text while container nodes omit it.
    Spells,
    /// Verifies `.md`/`.markdown` files are recognized and non-Markdown files are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 5 columns of `comment` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills all 5 columns of `comment` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting any named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies walking a non-Markdown path under `Detected` naming returns `WalkError::Unsupported`.
    DeclinesNonMarkdown,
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
        expect: Expect::Value("43"),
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
        name: CaseName("leaf_kinds_carry_text_and_container_nodes_omit_it"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,omitted"),
    },
    Case {
        name: CaseName("markdown_paths_are_recognized_and_other_paths_are_not"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("reads,reads,declines,declines"),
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
        name: CaseName("walk_declines_non_markdown_path_with_unsupported"),
        word: Word::Refuses,
        input: || Given::DeclinesNonMarkdown,
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// Runs `spells` for a concrete `Fillers` implementation.
fn spells_for<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
fn coverage_for<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.coverage(relation)
}

/// Runs `vocabulary` for a concrete `Fillers` implementation.
fn vocabulary_for<W>(walk: &W) -> WalkVocabulary
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.vocabulary()
}

/// Reads `KIND_COUNT` for a concrete `WalkProviderServicePort`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkProviderServicePort,
{
    usize::from(W::KIND_COUNT)
}

/// Classifies a `FillSummary` into a static label.
fn classify_fill(summary: &FillSummary) -> &'static str {
    match (
        &summary.answer,
        summary.sink.columns.len(),
        summary.row_count,
    ) {
        (FactAnswer::Answered(FillExtent::Asked), 5, 1) => "asked,5,1",
        _ => "unexpected",
    }
}

/// Probes an unsupported named relation through `instance`.
fn check_unsupported_named<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.md"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(&b"# a\n"[..]),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut scratch = instance.parser_scratch();
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let tree = TreeRead::writer(&mut file_tree, Count::from(syntax_types::kinds().count()));
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown: FileRelation {
            name: NameRef::literal("not-a-markdown-relation"),
            columns: &[],
        },
        unsupported: Flag::Lowered,
    };
    W::UseCase::from((instance, &mut *tree, &mut scratch, &mut visitor)).walk(request)?;
    Ok(if visitor.unsupported == Flag::Raised {
        "unsupported"
    } else {
        "unexpected"
    })
}

/// Checks that `instance`'s vocabulary aligns every kind and field bit with its name.
fn check_vocabulary<W>(instance: &W) -> &'static str
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let names = vocabulary_for(instance);
    let kinds_ok = syntax_types::kinds().all(|kind| {
        syntax_types::kind_of(syntax_types::kind_bits(kind)) == kind
            && names
                .kinds
                .0
                .get(usize::from(u16::from(syntax_types::kind_bits(kind))))
                == Some(&syntax_types::kind_name(kind))
    });
    let fields_ok = Field::iter().all(|field| {
        names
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

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    match given {
        Given::SelectedRecognition => Ok(probe_selected(&instance)),
        Given::KindCount => {
            if kind_count_of(&instance) == 43 && syntax_types::kinds().count() == 43 {
                Ok("43")
            } else {
                Ok("mismatch")
            }
        }
        Given::Vocabulary => Ok(check_vocabulary(&instance)),
        Given::LinkedNumbered => {
            let linked = contracts::linked().unwrap_or_else(|err| panic!("linked() failed: {err}"));
            let _reader = linked.as_ref().walk.open();
            Ok("opened")
        }
        Given::Spells => {
            let tok = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::Whitespace)),
            );
            let para = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Node(Node::Paragraph)),
            );
            Ok(match (tok, para) {
                (TextCarriage::Carries, TextCarriage::Omitted) => "carries,omitted",
                _ => "unexpected",
            })
        }
        Given::Recognition => {
            let md = instance.recognizes(SourcePath::from("README.md"));
            let markdown = instance.recognizes(SourcePath::from("guide.markdown"));
            let txt = instance.recognizes(SourcePath::from("notes.txt"));
            let rs = instance.recognizes(SourcePath::from("lib.rs"));
            Ok(match (md, markdown, txt, rs) {
                (
                    Recognition::Reads,
                    Recognition::Reads,
                    Recognition::Declines,
                    Recognition::Declines,
                ) => "reads,reads,declines,declines",
                _ => "unexpected",
            })
        }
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
        Given::DemandColumns => {
            let summary = FillProbe::new(&instance, QuietKit).fill(
                SourcePath::from("sample.md"),
                ByteSlice::from(b"<!-- hi -->\n".as_slice()),
                Relation::Comment,
                fixtures::all_columns(Count::from(5_usize)),
            )?;
            Ok(classify_fill(&summary))
        }
        Given::DemandExists => {
            let summary = FillProbe::new(&instance, QuietKit).fill(
                SourcePath::from("sample.md"),
                ByteSlice::from(b"<!-- hi -->\n".as_slice()),
                Relation::Comment,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => check_unsupported_named(&instance),
        Given::DeclinesNonMarkdown => {
            let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
            let mut reader = linked.as_ref().walk.open();
            let mut symbols = Symbols::default();
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("notes.txt"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(&b"hello\n"[..]),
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
