//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.

use super::fixtures::{FillSummary, UnsupportedNamedVisitor, all_columns, failing_walk, fill_with};
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::syntax::service::{kind_bits, kinds};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::walk;
use crate::outbound::syntax::types::SourceText;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Count, Coverage, Demand, FactAnswer, FieldRequest, FileId,
    FileRelation, FileTree, FillExtent, Fillers, Flag, LanguageNaming, NoteRequest, Recognition,
    Relation, RelationNeeds, SourcePath, TextCarriage, WalkError, WalkRequest,
};

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// Verifies `KIND_COUNT` equals the language's total kinds.
    KindCount,
    /// Verifies `Ident` carries text while `Error` omits it.
    Spells,
    /// Verifies `.rs` files are recognized as `Named` and non-Rust files are `NotMine`.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 4 columns of `function` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills `function` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting an unknown named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies `WalkError::Library` propagates when the syntax port fails.
    LibraryError,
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
        expect: Expect::Value("equal"),
    },
    Case {
        name: CaseName("a_token_spells_its_text_and_an_error_element_does_not"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,omitted"),
    },
    Case {
        name: CaseName("rs_paths_are_recognized_and_other_paths_are_not"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("named,not_mine"),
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
        name: CaseName("an_unknown_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("a_failing_syntax_port_propagates_library_error"),
        word: Word::Refuses,
        input: || Given::LibraryError,
        expect: Expect::Refusal(|err| selects(Matched(matches!(err, WalkError::Library)))),
    },
];

/// Runs `spells` for a concrete `Fillers` implementation.
fn spells_for<W>(_: &W, kind: ryo_language::KindBits) -> TextCarriage
where
    W: WalkUseCase + Fillers,
{
    W::spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
fn coverage_for<W>(_: &W, relation: Relation) -> Coverage
where
    W: WalkUseCase + Fillers,
{
    W::coverage(relation)
}

/// Reads `KIND_COUNT` for a concrete `WalkUseCase`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkUseCase,
{
    usize::from(W::KIND_COUNT)
}

/// Probes an unsupported named relation request against `instance`.
fn probe_unsupported_named<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkUseCase<Scratch = crate::inbound::use_cases::walk::use_case::RustScratch>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"fn f() {}".as_slice()),
        naming: LanguageNaming::Named,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let mut scratch = crate::inbound::use_cases::walk::use_case::RustScratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = ryo_language::writer(
        &mut file_tree,
        ryo_language::count_from_le_bytes(kinds().count().to_le_bytes()),
    );
    let mut visitor = UnsupportedNamedVisitor {
        request,
        unknown: FileRelation {
            name: ryo_language::name_ref_literal(b"not-a-rust-relation"),
            columns: &[],
        },
        unsupported: Flag::Lowered,
    };
    instance.walk(
        request,
        RelationNeeds(&[]),
        &mut tree,
        &mut scratch,
        &mut visitor,
    )?;
    if visitor.unsupported == Flag::Raised {
        Ok("unsupported")
    } else {
        Ok("unexpected")
    }
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = walk();
    match given {
        Given::KindCount => {
            if kind_count_of(&instance) == kinds().count() {
                Ok("equal")
            } else {
                Ok("mismatch")
            }
        }
        Given::Spells => {
            let ident = spells_for(&instance, kind_bits(Kind::Token(Token::Ident)));
            let err = spells_for(&instance, kind_bits(Kind::Token(Token::Error)));
            let label = match (ident, err) {
                (TextCarriage::Carries, TextCarriage::Omitted) => "carries,omitted",
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::Recognition => {
            let rs = instance.recognizes(SourcePath::from("src/lib.rs"), LanguageNaming::Detected);
            let py = instance.recognizes(SourcePath::from("app.py"), LanguageNaming::Detected);
            let label = match (rs, py) {
                (Recognition::Reads, Recognition::Declines) => "named,not_mine",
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
        Given::DemandColumns => {
            let FillSummary {
                answer,
                columns,
                rows,
            } = fill_with(
                &instance,
                SourcePath::from("sample.rs"),
                SourceText(b"fn alpha() {}"),
                Relation::Function,
                all_columns(Count::from(4_usize)),
            )?;
            let extent = match answer {
                FactAnswer::Answered(FillExtent::Asked) => "asked",
                FactAnswer::Answered(FillExtent::Whole)
                | FactAnswer::Partial(_)
                | FactAnswer::Refused(_) => "other",
            };
            Ok(Box::leak(
                format!("{extent},{},{}", usize::from(columns), usize::from(rows)).into_boxed_str(),
            ))
        }
        Given::DemandExists => {
            let FillSummary {
                answer,
                columns,
                rows,
            } = fill_with(
                &instance,
                SourcePath::from("sample.rs"),
                SourceText(b"fn alpha() {}"),
                Relation::Function,
                Demand::Exists,
            )?;
            let extent = match answer {
                FactAnswer::Answered(FillExtent::Asked) => "asked",
                FactAnswer::Answered(FillExtent::Whole)
                | FactAnswer::Partial(_)
                | FactAnswer::Refused(_) => "other",
            };
            Ok(Box::leak(
                format!("{extent},{},{}", usize::from(columns), usize::from(rows)).into_boxed_str(),
            ))
        }
        Given::UnsupportedNamed => probe_unsupported_named(&instance),
        Given::LibraryError => {
            let bad = failing_walk();
            drop(fill_with(
                &bad,
                SourcePath::from("sample.rs"),
                SourceText(b"fn f() {}"),
                Relation::Function,
                all_columns(Count::from(4_usize)),
            )?);
            Ok("unexpected")
        }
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
