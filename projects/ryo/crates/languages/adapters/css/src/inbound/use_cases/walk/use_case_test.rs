//! Unit tests for the CSS `walk` use case: kind/field vocabulary numbering, numbered visit,
//! path recognition, refusal of non-CSS files, and whole-relation fills under `Demand`.
use super::fixtures;
use super::fixtures::FillProbe;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::ParserScratch;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Field;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::observe::Observe as _;
use crate::lib_test::wiring;
use ryo_language::CatalogServicePort as _;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Relation;

use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};

use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as SyntaxReadServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use ryo_replay::{PointProbe, RecordingKit};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::IntoEnumIterator as _;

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
            Ok(contracts::walk().recognizes(path) == Recognition::Declines
                && contracts::selected_walk().recognizes(path) == Recognition::Reads)
        }
        Given::KindCount => Ok(kind_count(&contracts::walk()) == syntax_types::kinds().count()),
        Given::Vocabulary => {
            let names = contracts::walk().vocabulary();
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
            Ok(kinds_ok && fields_ok)
        }
        Given::NumberedVisit => {
            let linked = contracts::linked().map_err(|_err| WalkError::Unsupported)?;
            let _reader = linked.as_ref().walk.as_ref().open();
            Ok(linked
                .as_ref()
                .walk
                .as_ref()
                .named_declarations()
                .is_empty())
        }
        Given::WalkBehavior => {
            let css_walk = contracts::walk();
            let recognizes_ok = css_walk.recognizes(SourcePath::from("a.css"))
                == Recognition::Reads
                && css_walk.recognizes(SourcePath::from("a.scss")) == Recognition::Declines;
            let cols = Count::from(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(Relation::Comment)
                    .len(),
            );
            let by_columns = FillProbe::new(&css_walk, QuietKit).fill(
                SourcePath::from("a.css"),
                ByteSlice::from(b"/* hi */ a { color: red; }".as_slice()),
                Relation::Comment,
                fixtures::all_columns(cols),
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
            let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
            let mut reader = linked.as_ref().walk.as_ref().open();
            let mut symbols = Symbols::default();
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("a.scss"),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(&b"/* hi */"[..]),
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
            Ok(true)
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

/// Count reads separately from binding the parser to a file.
struct FailingSyntax(Arc<AtomicUsize>);

impl SyntaxOutboundPort<RecordingKit> for FailingSyntax {
    type Scratch = ParserScratch;
    fn scratch(&self) -> ParserScratch {
        ParserScratch::default()
    }
    type Reader<'a, Tree: TreeRead> = FailingReader<'a>;
}

/// A reader that cannot produce a usable syntax tree.
struct FailingReader<'a>(&'a AtomicUsize);

impl<'a, Tree: TreeRead> From<(&'a FailingSyntax, &'a mut Tree, &'a mut ParserScratch)>
    for FailingReader<'a>
{
    fn from((parser, _, _): (&'a FailingSyntax, &'a mut Tree, &'a mut ParserScratch)) -> Self {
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

impl<W: WalkProviderServicePort> ParsedVisitServicePort<W> for NoVisit {
    fn visit<'file>(&mut self, _file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        panic!("visited a failed CSS parse");
    }
}

/// The production walk must balance its syntax measurement before forwarding the error.
fn failed_parse() -> Result<bool, WalkError> {
    let point = PointProbe::new("css.walk.syntax");
    let calls = Arc::new(AtomicUsize::new(0));
    let words = ryo_provider_fixtures::dictionaries(point.worker());
    let trees = ryo_provider_fixtures::trees(point.worker());
    let worker = super::factory::new(
        point.worker(),
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: FileTrees::lookup(&trees).clone(),
                cells: ryo_provider_fixtures::cells(point.worker()),
                source: wiring::source(point.worker()),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    point.worker(),
                    words,
                    ryo_provider_fixtures::cells(point.worker()),
                ),
                relations: wiring::target_roles(point.worker()),
            },
            constructors: (
                |_, _, _, _, _| FailingSyntax(Arc::clone(&calls)),
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                super::readers::fills::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::nodes::factory::new,
                crate::domain::tokens::factory::new,
                crate::domain::walked_targets::factory::new,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    );
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(point.storage()));
    let writer = TreeRead::writer(&mut tree, Count::from(kind_count(&worker)));
    let request = crate::outbound::syntax::fixtures::contract::request(
        b"a {}",
        SourcePath::from("failed.css"),
    );
    let result = point
        .verify_once(|| invoke(&worker, writer, &mut NoVisit, request))
        .expect("one completed CSS syntax measurement on the worker");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    result.map(|()| true)
}

fn invoke<W, T>(
    worker: &W,
    writer: &mut T,
    visitor: &mut NoVisit,
    request: WalkRequest<'_>,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort,
    T: TreeRead,
{
    W::UseCase::from((worker, writer, &mut worker.parser_scratch(), visitor)).walk(request)
}
