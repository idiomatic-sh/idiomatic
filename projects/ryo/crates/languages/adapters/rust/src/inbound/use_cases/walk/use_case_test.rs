//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.

use super::fixtures::{
    CountingKit, FillSummary, UnsupportedNamedVisitor, all_columns, failing_walk,
    failing_walk_with, fill_with,
};
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::mention::constants::MENTION;
use crate::domain::syntax::service::{kind_bits, kinds};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::walk;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Count, Coverage, Demand, FactAnswer, FieldRequest, FileId,
    FileRelation, FileTree, FillExtent, Fillers, Flag, LanguageNaming, NoteRequest, Recognition,
    Relation, RelationNeeds, SourcePath, TextCarriage, WalkError, WalkRequest,
};
use std::sync::atomic::Ordering;

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// Verifies `KIND_COUNT` equals Rust's fixed 326 grammar kinds (169 nodes + 156 tokens + 1 extra).
    KindCount,
    /// Verifies `Ident` carries text while `Error` omits it.
    Spells,
    /// Verifies `.rs` files are recognized on `Detected`, non-Rust files and `Named` are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 4 columns of `function` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills `function` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting an unknown named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies requesting `mention` with a mismatched column list returns `WalkError::Unsupported`.
    MismatchedNamedColumns,
    /// Verifies `walk` declines `LanguageNaming::Named` with `WalkError::Unsupported`.
    WalkDeclinesNamed,
    /// Verifies `WalkError::Library` propagates when the syntax port fails.
    LibraryError,
    /// Verifies `rust.walk.syntax` instrument span is closed even when syntax reading returns `Err`.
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
        expect: Expect::Value("326"),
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
        expect: Expect::Value("reads,declines,declines"),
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
        name: CaseName("a_named_relation_with_mismatched_columns_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::MismatchedNamedColumns,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_declines_named_path_with_unsupported"),
        word: Word::Refuses,
        input: || Given::WalkDeclinesNamed,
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
fn probe_unsupported_named<W>(
    instance: &W,
    unknown: FileRelation,
) -> Result<&'static str, WalkError>
where
    W: WalkUseCase<Scratch = crate::inbound::use_cases::walk::use_case::RustScratch>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"fn f() {}".as_slice()),
        naming: LanguageNaming::Detected,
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
        unknown,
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

/// Classifies a `FillSummary` into a static label without heap leaking.
fn classify_fill(summary: &FillSummary) -> &'static str {
    match (
        &summary.answer,
        usize::from(summary.columns),
        usize::from(summary.rows),
    ) {
        (FactAnswer::Answered(FillExtent::Asked), 4, 1) => "asked,4,1",
        _ => "unexpected",
    }
}

/// Verifies that `walk` refuses `LanguageNaming::Named`.
fn probe_declines_named<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkUseCase<Scratch = crate::inbound::use_cases::walk::use_case::RustScratch>,
{
    let mut scratch = crate::inbound::use_cases::walk::use_case::RustScratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = ryo_language::writer(
        &mut file_tree,
        ryo_language::count_from_le_bytes(kinds().count().to_le_bytes()),
    );
    let request = WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"fn f() {}".as_slice()),
        naming: LanguageNaming::Named,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let mut visitor = UnsupportedNamedVisitor {
        request,
        unknown: MENTION,
        unsupported: Flag::Lowered,
    };
    instance.walk(
        request,
        RelationNeeds(&[]),
        &mut tree,
        &mut scratch,
        &mut visitor,
    )?;
    Ok("unexpected")
}

/// Verifies a failing syntax port still closes its `rust.walk.syntax` instrument span.
fn probe_error_closes_span() -> &'static str {
    let kit = CountingKit::default();
    let bad = failing_walk_with(kit.clone());
    let result = fill_with(
        &bad,
        SourcePath::from("sample.rs"),
        SyntaxSource(b"fn f() {}"),
        Relation::Function,
        all_columns(Count::from(4_usize)),
    );
    let enters = kit.enters.load(Ordering::Relaxed);
    let leaves = kit.leaves.load(Ordering::Relaxed);
    if matches!(result, Err(WalkError::Library)) && enters == 1 && leaves == 1 {
        "balanced"
    } else {
        "unbalanced"
    }
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = walk();
    match given {
        Given::KindCount => {
            if kind_count_of(&instance) == 326 && kinds().count() == 326 {
                Ok("326")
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
            let named = instance.recognizes(SourcePath::from("src/lib.rs"), LanguageNaming::Named);
            let label = match (rs, py, named) {
                (Recognition::Reads, Recognition::Declines, Recognition::Declines) => {
                    "reads,declines,declines"
                }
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
            let summary = fill_with(
                &instance,
                SourcePath::from("sample.rs"),
                SyntaxSource(b"fn alpha() {}"),
                Relation::Function,
                all_columns(Count::from(4_usize)),
            )?;
            Ok(classify_fill(&summary))
        }
        Given::DemandExists => {
            let summary = fill_with(
                &instance,
                SourcePath::from("sample.rs"),
                SyntaxSource(b"fn alpha() {}"),
                Relation::Function,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: ryo_language::name_ref_literal(b"not-a-rust-relation"),
                columns: &[],
            },
        ),
        Given::MismatchedNamedColumns => probe_unsupported_named(
            &instance,
            FileRelation {
                name: MENTION.name,
                columns: &[],
            },
        ),
        Given::WalkDeclinesNamed => probe_declines_named(&instance),
        Given::LibraryError => {
            let bad = failing_walk();
            drop(fill_with(
                &bad,
                SourcePath::from("sample.rs"),
                SyntaxSource(b"fn f() {}"),
                Relation::Function,
                all_columns(Count::from(4_usize)),
            )?);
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
