//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.
use super::fixtures;
use super::fixtures::{CountingKit, FillProbe, FillSummary, UnsupportedNamedVisitor};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::observe::Observe as _;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::KindBits;
use ryo_language::NameRef;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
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

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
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
        name: CaseName("the_walk_uses_the_injected_recognition_policy"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition,
        expect: Expect::Value("declines,reads"),
    },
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

/// Runs `spells` for a concrete `Fillers` implementation.
fn spells_for<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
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
        path: SourcePath::from("Cargo.toml"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"name = \"demo\"\n".as_slice()),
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
        (FactAnswer::Answered(FillExtent::Asked), 14, 1) => "asked,14,1",
        _ => "unexpected",
    }
}

/// Verifies a failing syntax port still closes its `toml.walk.syntax` instrument span.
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
        SourcePath::from("Cargo.toml"),
        ByteSlice::from(b"a = 1\n".as_slice()),
        Relation::Entry,
        fixtures::all_columns(Count::from(14_usize)),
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

/// Checks file recognition for `.toml`, lock files, and non-TOML paths.
fn probe_recognition(instance: &impl WalkProviderServicePort) -> &'static str {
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

fn probe_declines_other_path() -> Result<&'static str, WalkError> {
    let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
    let mut reader = linked.as_ref().walk.as_ref().open();
    let mut symbols = Symbols::default();
    reader.visit(
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("src/lib.rs"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"fn f() {}".as_slice()),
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

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    match given {
        Given::SelectedRecognition => Ok(probe_selected(&instance)),
        Given::KindCount
            if kind_count_of(&instance) == 32 && syntax_types::kinds().count() == 32 =>
        {
            Ok("32")
        }
        Given::KindCount => Ok("mismatch"),
        Given::Spells => {
            let tok = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::UnquotedKey)),
            );
            let err = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
            );
            let node = spells_for(&instance, syntax_types::kind_bits(Kind::Node(Node::Keyval)));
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
        Given::DemandColumns | Given::DemandExists => {
            let summary = FillProbe::new(
                &instance,
                QuietKit,
                FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
            )
            .fill(
                SourcePath::from("sample.toml"),
                ByteSlice::from(b"alpha = 1\n".as_slice()),
                Relation::Entry,
                if matches!(given, Given::DemandExists) {
                    Demand::Exists
                } else {
                    fixtures::all_columns(Count::from(14_usize))
                },
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: NameRef::literal("not-a-toml-relation"),
                columns: &[],
            },
        ),
        Given::WalkDeclinesOther => probe_declines_other_path(),
        Given::LibraryError => {
            let bad = fixtures::failing_walk();
            drop(
                FillProbe::new(
                    &bad,
                    QuietKit,
                    FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
                )
                .fill(
                    SourcePath::from("Cargo.toml"),
                    ByteSlice::from(b"a = 1\n".as_slice()),
                    Relation::Entry,
                    fixtures::all_columns(Count::from(14_usize)),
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
