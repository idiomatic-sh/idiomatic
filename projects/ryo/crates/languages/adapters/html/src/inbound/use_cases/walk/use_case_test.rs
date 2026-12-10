//! Behavioral tests for the HTML `walk` use case: vocabulary, kind/field numbering, recognition,
//! coverage, demand handling (`Columns` and `Exists`), unsupported named relations, and error
//! propagation with balanced instrumentation spans.

use super::fixtures::{
    CountingKit, FillSummary, UnsupportedNamedVisitor, all_columns, failing_walk,
    failing_walk_with, fill_with,
};
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::file_view::types::HtmlScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{
    field_bits, field_name, fields, kind_bits, kind_name, kind_of, kinds,
};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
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
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Verifies `KIND_COUNT` equals HTML's fixed 21 grammar kinds (15 nodes + 5 tokens + 1 extra).
    KindCount,
    /// Verifies vocabulary names every kind and field at its exact numeric code.
    Vocabulary,
    /// Verifies `linked(QuietKit)` hands the engine its numbered visit.
    LinkedNumbered,
    /// Verifies token and property leaf kinds carry text while container nodes omit it.
    Spells,
    /// Verifies `.html`/`.htm` files are recognized on `Detected`, while other paths and `Named` are declined.
    Recognition,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 5 columns of `comment` and answers `Answered(Asked)`.
    DemandColumns,
    /// Verifies `Demand::Exists` fills `comment` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting any named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies `walk` declines `LanguageNaming::Named` with `WalkError::Unsupported`.
    WalkDeclinesNamed,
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

/// Runs `vocabulary` for a concrete `Fillers` implementation.
fn vocabulary_for<W>(_: &W) -> ryo_language::WalkVocabulary
where
    W: WalkUseCase + Fillers,
{
    W::vocabulary()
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
    W: WalkUseCase<Scratch = HtmlScratch>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.html"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"<p>hi</p>".as_slice()),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let mut scratch = HtmlScratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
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

/// Verifies that `walk` refuses `LanguageNaming::Named`.
fn probe_declines_named<W>(instance: &W) -> Result<&'static str, WalkError>
where
    W: WalkUseCase<Scratch = HtmlScratch>,
{
    let mut scratch = HtmlScratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
    let request = WalkRequest {
        path: SourcePath::from("sample.html"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"<p>hi</p>".as_slice()),
        naming: LanguageNaming::Named,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let mut visitor = UnsupportedNamedVisitor {
        request,
        unknown: FileRelation {
            name: ryo_language::name_ref_literal(b"none"),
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
    Ok("unexpected")
}

/// Verifies a failing syntax port still closes its `html.walk.syntax` instrument span.
fn probe_error_closes_span() -> &'static str {
    let kit = CountingKit::default();
    let bad = failing_walk_with(kit.clone());
    let result = fill_with(
        &bad,
        SourcePath::from("sample.html"),
        SyntaxSource(b"<!-- hi -->"),
        Relation::Comment,
        all_columns(Count::from(5_usize)),
    );
    let enters = kit.enters.load(Ordering::Relaxed);
    let leaves = kit.leaves.load(Ordering::Relaxed);
    if matches!(result, Err(WalkError::Library)) && enters == 1 && leaves == 1 {
        "balanced"
    } else {
        "unbalanced"
    }
}

/// Checks that `vocabulary` names every kind and field at its numeric code.
fn probe_vocabulary<W>(instance: &W) -> &'static str
where
    W: WalkUseCase + Fillers,
{
    let vocab = vocabulary_for(instance);
    let kinds_ok = kinds().all(|kind| {
        kind_of(kind_bits(kind)) == kind
            && vocab.kinds.0.get(usize::from(u16::from(kind_bits(kind)))) == Some(&kind_name(kind))
    });
    let fields_ok = fields().all(|field| {
        vocab
            .fields
            .0
            .get(usize::from(u16::from(field_bits(field))))
            == Some(&field_name(field))
    });
    if kinds_ok && fields_ok {
        "aligned"
    } else {
        "mismatch"
    }
}

/// Checks path recognition across `.html`, `.htm`, non-HTML, and explicit `Named` requests.
fn probe_recognition<W>(instance: &W) -> &'static str
where
    W: WalkUseCase,
{
    let html = instance.recognizes(SourcePath::from("index.html"), LanguageNaming::Detected);
    let htm = instance.recognizes(SourcePath::from("index.htm"), LanguageNaming::Detected);
    let rs = instance.recognizes(SourcePath::from("lib.rs"), LanguageNaming::Detected);
    let named = instance.recognizes(SourcePath::from("index.html"), LanguageNaming::Named);
    match (html, htm, rs, named) {
        (Recognition::Reads, Recognition::Reads, Recognition::Declines, Recognition::Declines) => {
            "reads,reads,declines,declines"
        }
        _ => "unexpected",
    }
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = walk();
    match given {
        Given::KindCount => Ok(if kind_count_of(&instance) == 21 && kinds().count() == 21 {
            "21"
        } else {
            "mismatch"
        }),
        Given::Vocabulary => Ok(probe_vocabulary(&instance)),
        Given::LinkedNumbered => {
            let Ok(linked) = crate::linked(QuietKit) else {
                return Ok("link-failed");
            };
            let _reader = linked.walk().open();
            Ok("opened")
        }
        Given::Spells => {
            let tok = spells_for(&instance, kind_bits(Kind::Token(Token::Characters)));
            let prop = spells_for(&instance, kind_bits(Kind::Node(Node::Name)));
            let elem = spells_for(&instance, kind_bits(Kind::Node(Node::Element)));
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
        Given::DemandColumns => {
            let summary = fill_with(
                &instance,
                SourcePath::from("sample.html"),
                SyntaxSource(b"<!-- note -->"),
                Relation::Comment,
                all_columns(Count::from(5_usize)),
            )?;
            Ok(classify_fill(&summary))
        }
        Given::DemandExists => {
            let summary = fill_with(
                &instance,
                SourcePath::from("sample.html"),
                SyntaxSource(b"<!-- note -->"),
                Relation::Comment,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: ryo_language::name_ref_literal(b"not-an-html-relation"),
                columns: &[],
            },
        ),
        Given::WalkDeclinesNamed => probe_declines_named(&instance),
        Given::LibraryError => {
            let bad = failing_walk();
            drop(fill_with(
                &bad,
                SourcePath::from("sample.html"),
                SyntaxSource(b"<!-- note -->"),
                Relation::Comment,
                all_columns(Count::from(5_usize)),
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
