//! Unit tests for the CSS `walk` use case: kind/field vocabulary numbering, numbered visit,
//! path recognition, refusal of non-CSS files, and whole-relation fills under `Demand`.

use super::fixtures::{FillProbe, all_columns};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::{
    field_bits, field_name, fields, kind_bits, kind_name, kind_of, kinds,
};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{selected_walk, walk};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Count, Demand, FactAnswer, FieldRequest, FileId,
    Fillers as _, LanguageNaming, NoteRequest, Recognition, Relation, SourcePath, Symbols,
    VisitRequest, WalkError, WalkRequest, WordRequest,
};

/// Scenarios exercising the CSS `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// The caller can select a file that the native language would skip.
    SelectedRecognition,
    /// `KIND_COUNT` equals the number of CSS grammar kinds.
    KindCount,
    /// `vocabulary()` names every CSS kind and field at its exact code.
    Vocabulary,
    /// `linked()` hands the engine its numbered visit.
    NumberedVisit,
    /// Walking a CSS file fills `comment` under both `Demand::Columns` and `Demand::Exists`.
    WalkBehavior,
    /// Walking a non-CSS file returns `WalkError::Unsupported`.
    UnsupportedFile,
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = bool;
/// Case error type.
type Failure = WalkError;

/// Unit test table for the CSS `walk` use case.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_walk_uses_the_injected_recognition_policy"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_languages_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("the_walk_names_each_kind_and_each_field_at_its_code"),
        word: Word::Succeeds,
        input: || Given::Vocabulary,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("the_linked_provider_hands_the_engine_its_numbered_visit"),
        word: Word::Succeeds,
        input: || Given::NumberedVisit,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("walk_behavior"),
        word: Word::Succeeds,
        input: || Given::WalkBehavior,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_non_css_file_is_unsupported"),
        word: Word::Refuses,
        input: || Given::UnsupportedFile,
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// Read the declared count from the provider selected by the test fixture.
fn kind_count<W>(_: &W) -> usize
where
    W: WalkProviderServicePort,
{
    usize::from(W::KIND_COUNT)
}

/// Runs one `walk` use-case scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Given::SelectedRecognition => {
            let path = SourcePath::from("selected.probe");
            Ok(walk().recognizes(path) == Recognition::Declines
                && selected_walk().recognizes(path) == Recognition::Reads)
        }
        Given::KindCount => Ok(kind_count(&walk()) == kinds().count()),
        Given::Vocabulary => {
            let names = walk().vocabulary();
            let kinds_ok = kinds().all(|kind| {
                kind_of(kind_bits(kind)) == kind
                    && names.kinds.0.get(usize::from(u16::from(kind_bits(kind))))
                        == Some(&kind_name(kind))
            });
            let fields_ok = fields().all(|field| {
                names
                    .fields
                    .0
                    .get(usize::from(u16::from(field_bits(field))))
                    == Some(&field_name(field))
            });
            Ok(kinds_ok && fields_ok)
        }
        Given::NumberedVisit => {
            let linked =
                crate::fixtures::contracts::linked().map_err(|_err| WalkError::Unsupported)?;
            let _reader = linked.walk().open();
            Ok(linked.walk().named_declarations().is_empty())
        }
        Given::WalkBehavior => {
            let css_walk = walk();
            let recognizes_ok = css_walk.recognizes(SourcePath::from("a.css"))
                == Recognition::Reads
                && css_walk.recognizes(SourcePath::from("a.scss")) == Recognition::Declines;
            let cols = Count::from(CatalogService.kinds(Relation::Comment).len());
            let by_columns = FillProbe::new(&css_walk, QuietKit).fill(
                SourcePath::from("a.css"),
                SyntaxSource(b"/* hi */ a { color: red; }"),
                Relation::Comment,
                all_columns(cols),
            )?;
            let by_exists = FillProbe::new(&css_walk, QuietKit).fill(
                SourcePath::from("a.css"),
                SyntaxSource(b"/* hi */ a { color: red; }"),
                Relation::Comment,
                Demand::Exists,
            )?;
            Ok(recognizes_ok
                && matches!(by_columns.answer, FactAnswer::Answered(_))
                && by_columns.row_count == 1
                && matches!(by_exists.answer, FactAnswer::Answered(_))
                && by_exists.row_count == 1)
        }
        Given::UnsupportedFile => {
            let linked = crate::fixtures::contracts::linked().map_err(|_err| WalkError::Library)?;
            let mut reader = linked.walk().open();
            let (mut tree, mut symbols) = (
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
                Symbols::default(),
            );
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("a.scss"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(&b"/* hi */"[..]),
                        fields: FieldRequest::Wanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut tree,
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok(true)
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
