//! Verifies that the instrumented provider enters and leaves
//! every Markdown point (`markdown.walk.syntax`, `markdown.walk.finished`) in LIFO pairs.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::sync::{Arc, Mutex};

/// File views must open inside the worker's publication span.
const VIEW_OPEN: &str = "ryo_markdown::domain::file_view::service::FileViewService.open";

/// Walk and source-reader points expected once per accepted file.
const MARKDOWN_POINTS: [&str; 4] = [
    "markdown.walk.syntax",
    "language.source.prefix",
    "markdown.walk.finished",
    VIEW_OPEN,
];

/// One recorded enter or leave event.
#[derive(Clone, Debug)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count slice length.
    Leave(&'static str, usize),
}

/// Thread-safe `Instruments` recorder capturing point enter/leave events.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared event log.
    events: Arc<Mutex<Vec<Event>>>,
}

impl PointLog {
    /// Returns a snapshot of recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log poisoned: {err}"))
    }
}

impl Instruments for PointLog {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(name));
        }
        name
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start, counts.len()));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Verifies strict LIFO nesting across all recorded events and that every Markdown point fired
/// the expected number of times.
fn assert_lifo_and_paired(events: &[Event], expected_files: usize) {
    let mut stack: Vec<&'static str> = Vec::new();
    for ev in events {
        match *ev {
            Event::Enter(name) => {
                if name == VIEW_OPEN {
                    assert_eq!(
                        stack.last(),
                        Some(&"markdown.walk.finished"),
                        "view opened outside the publication span"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, _counts) => {
                let popped = stack.pop();
                assert_eq!(
                    popped,
                    Some(name),
                    "LIFO point balance violated: left {name} while top was {popped:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed measurement points remained on stack: {stack:?}"
    );
    for point_name in MARKDOWN_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == point_name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(recorded, _) if *recorded == point_name))
            .count();
        assert_eq!(
            enters, expected_files,
            "expected point {point_name} to be entered {expected_files} times (got {enters})"
        );
        assert_eq!(
            enters, leaves,
            "point {point_name} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Runs the Markdown instrumentation point check across valid and declined files.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    // A matching row set alone cannot certify either a fill or a tree projection.
    let complete = FactAnswer::Answered(FillExtent::Asked);
    assert!(
        !contract::matches_answer(Relation::Comment, None),
        "a fill must report coverage"
    );
    assert!(
        !contract::matches_answer(Relation::SyntaxTree, Some(&complete)),
        "a tree projection must have no fill answer"
    );
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_markdown::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 2] = [
        ("README.md", b"# Hello\n\nSome *prose* and `code`.\n"),
        (
            "docs/guide.markdown",
            b"<!-- comment -->\n## Section\n\n[link](../README.md)\n",
        ),
    ];
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx + 1).unwrap_or(u32::MAX));
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: file_id,
                source: ByteSlice::from(*bytes),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut symbols, &mut |_file, _syms| {})
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
    }

    let events = log.snapshot()?;
    assert_lifo_and_paired(&events, sources.len());

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.rs"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"fn main() {}\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut symbols, &mut |_file, _syms| {});
    assert!(
        declined.is_err(),
        "non-Markdown file must return Err from walk"
    );
    let after_error = log.snapshot()?;
    assert_lifo_and_paired(&after_error, sources.len());
    Ok(())
}

/// Compare repeated ordered rows on a populated document and a silent one.
fn check_writer_rounds() -> Result<(), String> {
    const SCOPES: &str = "ryo_markdown::domain::model::service::ModelService.visit_scopes";
    let writers = [
        (
            Relation::StringLiteral,
            "ryo_markdown::domain::walked_prose::service::WalkedProseService.string_literal_rows",
        ),
        (
            Relation::Defines,
            "ryo_markdown::domain::walked_prose::service::WalkedProseService.defines_rows",
        ),
        (
            Relation::Prose,
            "ryo_markdown::domain::walked_prose::service::WalkedProseService.prose_rows",
        ),
        (Relation::Scope, SCOPES),
    ];
    let cases = [
        ("# Title\n\nA `code` word.\n\n## Sub\n", [1, 2, 3, 3], 0),
        (
            "<a id=left></a> and <span id=right></span>",
            [0, 2, 1, 1],
            6,
        ),
        ("<span>plain</span>", [0, 0, 1, 1], 2),
        ("", [0, 0, 0, 1], 0),
    ];
    for (source, expected, anchor_pulls) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.md"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        super::tables_fake::check_file(
            &mut linked.as_ref().walk.open(),
            request,
            &mut Symbols::default(),
            Batches {
                writers,
                expected,
                source,
            },
        )
        .map_err(|err| format!("writer walk failed: {err:?}"))?;
        assert_writer_order(&log.snapshot()?, source, &writers, expected, anchor_pulls);
    }
    Ok(())
}

/// Verify the selected batches and the one shared settlement in request order.
fn assert_writer_order(
    events: &[Event],
    source: &str,
    writers: &[(Relation, &str); 4],
    [strings, names, runs, owners]: [usize; 4],
    anchor_pulls: usize,
) {
    const SETTLE: &str = "ryo_markdown::domain::walked_model::service::FileViews.settle";
    const RUNS: &str = "ryo_markdown::domain::inline_prose::service::InlineProseService.visit_runs";
    const ANCHORS: &str = "ryo_markdown::domain::labels::service::LabelsService.visit_anchors";
    assert_lifo_and_paired(events, 1);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::Enter(ANCHORS)))
            .count(),
        2 * anchor_pulls,
        "each request pulls every anchor and exhausts every HTML span in {source}"
    );
    let actual: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(name)
                if *name == SETTLE
                    || *name == RUNS
                    || writers.iter().any(|(_, point)| point == name) =>
            {
                Some(*name)
            }
            Event::Enter(_) | Event::Leave(..) => None,
        })
        .collect();
    // All requests share one settlement, with a fresh scope pass per scope request.
    let [(_, code), (_, definitions), (_, prose), (_, scopes)] = *writers;
    let mut ordered = vec![code; 2 * (strings + 1)];
    ordered.push(SETTLE);
    ordered.extend(std::iter::repeat_n(definitions, 2 * (names + 1)));
    for _ in 0..2 * (runs + 1) {
        ordered.extend([prose, RUNS]);
    }
    ordered.extend(std::iter::repeat_n(scopes, 2 * (owners + 1)));
    assert_eq!(
        actual, ordered,
        "two complete pulls per batch including exhaustion on {source}"
    );
}
/// Inspect one file with the selected worker's bound facts.
struct Batches<'a> {
    /// Relations paired with their writer points.
    writers: [(Relation, &'static str); 4],
    /// Expected row counts for the four writers.
    expected: [usize; 4],
    /// Source text supplied to the parser.
    source: &'a str,
}
impl CheckFile for Batches<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            writers,
            expected,
            source,
        } = self;

        for ((relation, _), count) in writers.into_iter().zip(expected) {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut first = ColumnSink::default();
            let mut again = ColumnSink::default();
            for rows in [&mut first, &mut again] {
                let answer =
                    super::tables_fake::fill(facts, relation, &demand, file.fact_words, rows);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Asked),
                    "{relation:?} on {source}"
                );
                assert_eq!(
                    rows.columns.first().map(Vec::len),
                    Some(count),
                    "{relation:?} on {source}"
                );
            }
            assert_eq!(
                first.columns, again.columns,
                "repeat {relation:?} on {source}"
            );
        }
    }
}
