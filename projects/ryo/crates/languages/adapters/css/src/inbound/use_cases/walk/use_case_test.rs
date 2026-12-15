//! Unit tests for the CSS `walk` use case: kind/field vocabulary numbering, numbered visit,
//! path recognition, refusal of non-CSS files, and whole-relation fills under `Demand`.

use super::fixtures::{FillProbe, all_columns};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{CssScratch, ParserScratch};
use crate::domain::syntax::service::{
    field_bits, field_name, fields, kind_bits, kind_name, kind_of, kinds,
};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{selected_walk, walk};
use ryo_language::walk::interface::{
    SyntaxOutboundPort, SyntaxReadServicePort, WalkProviderServicePort, WalkUseCase as _,
};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Count, Demand, FactAnswer, FieldRequest, FileId,
    Fillers as _, LanguageNaming, NoteRequest, Recognition, Relation, SourcePath, Symbols,
    VisitRequest, WalkError, WalkRequest, WordRequest,
};
use ryo_replay::{PointProbe, RecordingKit};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    /// The bound syntax reader fails before a file can be visited.
    ParserFailure,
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
        name: CaseName("a_failed_parse_closes_the_measurement_without_visiting"),
        word: Word::Refuses,
        input: || Given::ParserFailure,
        expect: Expect::Error(WalkError::Library),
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
                ByteSlice::from(b"/* hi */ a { color: red; }".as_slice()),
                Relation::Comment,
                all_columns(cols),
            )?;
            let by_exists = FillProbe::new(&css_walk, QuietKit).fill(
                SourcePath::from("a.css"),
                ByteSlice::from(b"/* hi */ a { color: red; }".as_slice()),
                Relation::Comment,
                Demand::Exists,
            )?;
            Ok(recognizes_ok
                && matches!(by_columns.answer, FactAnswer::Answered(_))
                && by_columns.row_count == 1
                && matches!(by_exists.answer, FactAnswer::Answered(_))
                && by_exists.row_count == 1)
        }
        Given::ParserFailure => failed_parse(),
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

/// Count reads separately from binding the parser to a file.
struct FailingSyntax(Arc<AtomicUsize>);

impl SyntaxOutboundPort<RecordingKit> for FailingSyntax {
    type Scratch = ParserScratch;
    type Reader<'a, 'tree: 'a> = FailingReader<'a>;
}

/// A reader that cannot produce a usable syntax tree.
struct FailingReader<'a>(&'a AtomicUsize);

impl<'a, 'tree: 'a>
    From<(
        &'a FailingSyntax,
        &'a mut ryo_language::FileTreeWriter<'tree, RecordingKit>,
        &'a mut ParserScratch,
    )> for FailingReader<'a>
{
    fn from(
        (parser, _, _): (
            &'a FailingSyntax,
            &'a mut ryo_language::FileTreeWriter<'tree, RecordingKit>,
            &'a mut ParserScratch,
        ),
    ) -> Self {
        Self(&parser.0)
    }
}

impl SyntaxReadServicePort for FailingReader<'_> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        assert_eq!(request.path, SourcePath::from("failed.css"));
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        Err(WalkError::Library)
    }
}

/// A failed parse must never publish a partial tree.
struct NoVisit;

impl<W: WalkProviderServicePort> ryo_language::ParsedVisitServicePort<W> for NoVisit {
    fn visit<'file>(
        &mut self,
        _file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        panic!("visited a failed CSS parse");
    }
}

/// The production walk must balance its syntax measurement before forwarding the error.
fn failed_parse() -> Result<bool, WalkError> {
    let point = PointProbe::new("css.walk.syntax");
    let view = crate::factory::build_view(
        point.worker(),
        ryo_language::testing::dictionaries::factory::new(point.worker()),
    );
    let targets = crate::factory::build_targets(point.worker(), view.clone());
    let readers = crate::factory::build_readers(
        point.worker(),
        ryo_language::testing::dictionaries::factory::new(point.worker()),
        view.clone(),
        targets,
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let worker = super::factory::new(
        point.worker(),
        FailingSyntax(Arc::clone(&calls)),
        crate::domain::language::factory::new(point.worker()),
        view,
        super::readers::fills::factory::new(point.worker(), readers),
    );
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(point.storage()));
    let mut writer = ryo_language::writer(&mut tree, Count::from(kind_count(&worker)));
    let request = crate::outbound::syntax::fixtures::contract::request(
        b"a {}",
        SourcePath::from("failed.css"),
    );
    let result = point
        .verify_once(|| {
            ryo_language::walk::factory::new(
                &worker,
                &mut writer,
                &mut CssScratch::default(),
                &mut NoVisit,
            )
            .walk(request)
        })
        .expect("one completed CSS syntax measurement on the worker");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    result.map(|()| true)
}
