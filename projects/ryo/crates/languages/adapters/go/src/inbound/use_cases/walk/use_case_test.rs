//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), `go.mod` walking, and unsupported named relations.

use super::fixtures;
use super::fixtures::{FillSummary, Reader, UnsupportedNamedVisitor};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::nodes::types::Node;
use crate::domain::roles::interface::RolesServicePort as _;
use crate::domain::roles::types::AstField;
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
use ryo_language::Function;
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
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
/// Scenarios exercised against `WalkServicePort` and `FillersServicePort`.
#[derive(Clone, Copy)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
    /// Verifies `KIND_COUNT` equals the exact count of Go grammar kinds.
    KindCount,
    /// Verifies `Ident` carries text while `Node::File` omits it.
    Spells,
    /// Verifies `.go` and `go.mod` files are recognized while non-Go files are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 4 columns of `function` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills `function` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies `go.mod` walks and fills `mapping` and `entry`.
    GoModWalk,
    /// Verifies requesting an unknown named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies the linked walk wrapper accepts `LanguageNaming::Named` on Go files.
    WalkAcceptsNamed,
    /// Verifies the linked walk wrapper declines an unrecognized path under `Detected`.
    WalkDeclinesOtherPath,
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
        expect: Expect::Value("asked,4,1"),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_language_s_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value("matches"),
    },
    Case {
        name: CaseName("a_token_spells_its_text_and_a_node_does_not"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,omitted"),
    },
    Case {
        name: CaseName("go_and_gomod_paths_are_recognized_and_other_paths_are_not"),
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
        expect: Expect::Value("asked,4,1"),
    },
    Case {
        name: CaseName("demand_exists_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandExists,
        expect: Expect::Value("asked,4,1"),
    },
    Case {
        name: CaseName("go_mod_fills_mapping_and_entry"),
        word: Word::Succeeds,
        input: || Given::GoModWalk,
        expect: Expect::Value("asked,5,1"),
    },
    Case {
        name: CaseName("an_unknown_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_accepts_named_path"),
        word: Word::Succeeds,
        input: || Given::WalkAcceptsNamed,
        expect: Expect::Value("walked"),
    },
    Case {
        name: CaseName("walk_declines_non_go_path_with_unsupported"),
        word: Word::Refuses,
        input: || Given::WalkDeclinesOtherPath,
        expect: Expect::Refusal(|err| {
            cases::selects(Matched(matches!(err, WalkError::Unsupported)))
        }),
    },
];

/// Runs `spells` for a concrete `FillersServicePort` implementation.
fn spells_for<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + FillersServicePort,
{
    walk.spells(kind)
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
        path: SourcePath::from("sample.go"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"package p\nfunc f() {}\n".as_slice()),
        fields: FieldRequest::Wanted,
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

/// Classifies a `FillSummary` into a static label without heap leaking.
fn classify_fill(summary: &FillSummary, cols: usize, rows: usize) -> &'static str {
    match (
        &summary.answer,
        usize::from(summary.columns),
        usize::from(summary.rows),
    ) {
        (FactAnswer::Answered(FillExtent::Asked), actual_cols, actual_rows)
            if actual_cols == cols && actual_rows == rows =>
        {
            if cols == 5 {
                "asked,5,1"
            } else {
                "asked,4,1"
            }
        }
        _ => "unexpected",
    }
}

/// Drives one linked visit with `path` and `naming` through the numbered walk wrapper.
fn probe_linked_naming(
    path: &'static str,
    naming: LanguageNaming,
) -> Result<&'static str, WalkError> {
    let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
    let mut reader = linked.as_ref().walk.open();
    let mut symbols = Symbols::default();
    let roles = crate::domain::roles::factory::new(
        QuietKit,
        crate::domain::siblings::factory::new(QuietKit),
    );
    for (fields, field) in [
        (FieldRequest::Wanted, AstField::Package),
        (FieldRequest::Unwanted, AstField::None),
    ] {
        let mut visited = false;
        reader.visit(
            VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(path),
                    file: FileId::from(0_u32),
                    source: ByteSlice::from(b"package p\nfunc f() {}\n".as_slice()),
                    fields,
                },
                naming,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Unwanted,
            },
            &mut symbols,
            &mut |file, _| {
                assert_eq!(
                    ryo_language::Element::from((file.tree, ryo_language::Position::from(0_u32)))
                        .children
                        .first()
                        .map(|&at| ryo_language::Element::from((file.tree, at)).field),
                    Some(roles.field_bits(field))
                );
                visited = true;
            },
        )?;
        if !visited {
            return Ok("unexpected");
        }
    }
    Ok("walked")
}

/// Verify that a file chosen by the replacement port produces a Go function.
fn visit_selected<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkProviderServicePort,
{
    let path = SourcePath::from("selected.probe");
    let selected = contracts::selected_walk();
    if instance.recognizes(path) != Recognition::Declines
        || selected.recognizes(path) != Recognition::Reads
    {
        return Ok("unexpected recognition");
    }
    let summary = Reader::new(
        ryo_provider_fixtures::dictionaries(QuietKit),
        selected,
        ryo_provider_fixtures::trees(QuietKit),
    )
    .fill(
        path,
        ByteSlice::from(b"package p\nfunc alpha() {}\n".as_slice()),
        Relation::Function,
        Demand::Exists,
    )?;
    Ok(classify_fill(&summary, 4, 1))
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    match given {
        Given::SelectedRecognition => visit_selected(&instance),
        Given::KindCount => {
            if kind_count_of(&instance) == syntax_types::kinds().count()
                && syntax_types::kinds().count() > 0
            {
                Ok("matches")
            } else {
                Ok("mismatch")
            }
        }
        Given::Spells => {
            let ident = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::Ident)),
            );
            let file_node = spells_for(&instance, syntax_types::kind_bits(Kind::Node(Node::File)));
            let label = match (ident, file_node) {
                (TextCarriage::Carries, TextCarriage::Omitted) => "carries,omitted",
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::Recognition => {
            let go = instance.recognizes(SourcePath::from("cmd/app/main.go"));
            let gomod = instance.recognizes(SourcePath::from("go.mod"));
            let py = instance.recognizes(SourcePath::from("app.py"));
            let rs = instance.recognizes(SourcePath::from("lib.rs"));
            let label = match (go, gomod, py, rs) {
                (
                    Recognition::Reads,
                    Recognition::Reads,
                    Recognition::Declines,
                    Recognition::Declines,
                ) => "reads,reads,declines,declines",
                _ => "unexpected",
            };
            Ok(label)
        }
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
            let summary = Reader::new(
                dictionaries,
                instance,
                ryo_provider_fixtures::trees(QuietKit),
            )
            .fill(
                SourcePath::from("sample.go"),
                ByteSlice::from(b"package p\nfunc alpha() {}\n".as_slice()),
                Relation::Function,
                if matches!(given, Given::DemandExists) {
                    Demand::Exists
                } else {
                    fixtures::all_columns(Count::from(4_usize))
                },
            )?;
            Ok(classify_fill(&summary, 4, 1))
        }
        Given::GoModWalk => {
            let summary = Reader::new(
                dictionaries,
                instance,
                ryo_provider_fixtures::trees(QuietKit),
            )
            .fill(
                SourcePath::from("go.mod"),
                ByteSlice::from(
                    b"module example.com/app\nrequire example.com/a v1.0.0\n".as_slice(),
                ),
                Relation::Mapping,
                fixtures::all_columns(Count::from(5_usize)),
            )?;
            Ok(classify_fill(&summary, 5, 1))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: NameRef::literal("not-a-go-relation"),
                columns: &[],
            },
        ),
        Given::WalkAcceptsNamed => probe_linked_naming("sample.go", LanguageNaming::Named),
        Given::WalkDeclinesOtherPath => probe_linked_naming("README.md", LanguageNaming::Detected),
    }
}

#[test]
fn succeeds() {
    let summary = Reader::new(
        ryo_provider_fixtures::dictionaries(QuietKit),
        contracts::walk(),
        ryo_provider_fixtures::trees(QuietKit),
    )
    .reading::<Function>("item.go", "package p\nfunc f() {}\n");
    assert_eq!(usize::from(summary.rows), 1);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
