//! Instrumentation points integration test: verifies `ryo_markdown::linked(log)` enters and leaves
//! every Markdown point (`markdown.walk.syntax`, `markdown.walk.finished`) in LIFO pairs.

use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageNaming, MeasurementCount, NoteRequest,
    OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use std::sync::{Arc, Mutex};

/// Walk and source-reader points expected once per accepted file.
const MARKDOWN_POINTS: [&str; 3] = [
    "markdown.walk.syntax",
    "language.source.prefix",
    "markdown.walk.finished",
];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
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
            Event::Enter(name) => stack.push(name),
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
    check_vocabulary()?;
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked = ryo_markdown::linked(log.clone())
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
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
    use super::{contract::all_columns, tables_fake::ColumnSink};
    use ryo_language::{Catalog as _, CatalogService, FactAnswer, FillExtent, Relation};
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
        ("# Title\n\nA `code` word.\n\n## Sub\n", [1, 2, 3, 3]),
        ("<a id=left></a> and <span id=right></span>", [0, 2, 1, 1]),
        ("", [0, 0, 0, 1]),
    ];
    for (source, expected) in cases {
        let log = PointLog::default();
        let linked =
            ryo_markdown::linked(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.md"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        linked
            .walk()
            .open()
            .visit(
                request,
                &mut ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                    log.clone(),
                )),
                &mut Symbols::default(),
                &mut |file, _| {
                    for ((relation, _), count) in writers.into_iter().zip(expected) {
                        let demand = all_columns(CatalogService.kinds(relation).len());
                        let mut first = ColumnSink::default();
                        let mut again = ColumnSink::default();
                        for rows in [&mut first, &mut again] {
                            let answer = file.facts.fill(relation, &demand, file.fact_words, rows);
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
                },
            )
            .map_err(|err| format!("writer walk failed: {err:?}"))?;
        assert_writer_order(&log.snapshot()?, source, &writers);
    }
    Ok(())
}

/// Verify the selected batches and the one shared settlement in request order.
fn assert_writer_order(
    events: &[Event],
    source: &str,
    writers: &[(ryo_language::Relation, &str); 4],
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
        if source.contains("<a") { 2 } else { 0 },
        "one anchor batch per definitions request with HTML"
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
    let ordered = [
        code,
        code,
        SETTLE,
        definitions,
        definitions,
        prose,
        RUNS,
        prose,
        RUNS,
        scopes,
        scopes,
    ];
    assert_eq!(actual, ordered, "one writer per request for {source}");
}

/// The selected grammar records inside vocabulary assembly on the same kit.
fn check_vocabulary() -> Result<(), String> {
    const VOCABULARY: &str = "ryo_markdown::inbound::use_cases::walk::service::vocabulary";
    const KINDS: &str = "ryo_markdown::domain::syntax::service::kind_names";
    let log = PointLog::default();
    let linked = ryo_markdown::linked(log.clone()).map_err(|err| err.to_string())?;
    let before = log.snapshot()?.len();
    let _names = linked.walk().vocabulary();
    assert_eq!(
        log.snapshot()?.into_iter().skip(before).collect::<Vec<_>>(),
        [
            Event::Enter(VOCABULARY),
            Event::Enter(KINDS),
            Event::Leave(KINDS, 0),
            Event::Leave(VOCABULARY, 0),
        ],
        "the full vocabulary encloses exactly one ordered grammar read"
    );
    Ok(())
}
