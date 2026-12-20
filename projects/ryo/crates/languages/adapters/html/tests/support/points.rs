//! Verifies that the instrumented provider enters and leaves
//! every HTML point (`html.walk.syntax`, `html.walk.finished`) in strict LIFO balanced pairs.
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

/// The view opens within the worker's tree publication span.
const VIEW_OPEN: &str = "ryo_html::domain::file_view::service::FileViewService.open";

/// Expected HTML instrumentation point literals.
const EXPECTED_POINTS: [&str; 3] = ["html.walk.syntax", "html.walk.finished", VIEW_OPEN];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count total.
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

/// Verifies strict LIFO nesting across all recorded events and confirms every declared HTML point fired.
fn assert_all_points_lifo_balanced(events: &[Event]) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => {
                if name == VIEW_OPEN {
                    assert_eq!(
                        stack.last(),
                        Some(&"html.walk.finished"),
                        "view opened outside the publication span"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, count) => {
                assert!(
                    count < usize::MAX,
                    "recorded count length must be bounded for {name}"
                );
                let top = stack.pop();
                assert_eq!(
                    top,
                    Some(name),
                    "LIFO point balance violation: leaving {name}, top of stack was {top:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrumentation points remaining on stack: {stack:?}"
    );
    for name in EXPECTED_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(recorded, _) if *recorded == name))
            .count();
        assert!(
            enters > 0,
            "expected point {name} to be entered at least once"
        );
        assert_eq!(
            enters, leaves,
            "point {name} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Runs the HTML instrumentation point balance check across valid and declined walks.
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
        .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 5] = [
        ("index.html", b"<!doctype html><p>Hello</p>\n"),
        (
            "about.htm",
            b"<!-- note --><section id=\"a\"><h1>Hi</h1></section>\n",
        ),
        (
            "docs/external.html",
            br#"<base href="https://example.org/docs/">"#,
        ),
        (
            "docs/relative.html",
            br#"<base href="../assets/?raw=1#main">"#,
        ),
        ("docs/fragment.html", br##"<base href="#here">"##),
    ];
    // The source point predates reader injection. Count it per file to catch bypasses and duplicates.
    let prefix_reads = |events: &[Event]| {
        events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter("language.source.prefix")))
            .count()
    };
    let mut visited = 0;
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx + 1_usize).unwrap_or(u32::MAX));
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
        visited += 1;
        assert_eq!(
            prefix_reads(&log.snapshot()?),
            visited,
            "one source prefix per parse through {path}"
        );
    }

    let events = log.snapshot()?;
    assert_all_points_lifo_balanced(&events);
    assert_base_resolution(&events);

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
    assert!(declined.is_err(), "non-HTML file must return Err from walk");
    let after_error = log.snapshot()?;
    assert_eq!(
        prefix_reads(&after_error),
        visited,
        "declined path must not read a prefix"
    );
    assert_all_points_lifo_balanced(&after_error);
    Ok(())
}

/// Compare repeated ordered rows on a populated document and a silent one.
fn check_writer_rounds() -> Result<(), String> {
    let writers = [
        (
            Relation::Scope,
            "ryo_html::domain::walked_values::service::WalkedValuesService.scope_rows",
        ),
        (
            Relation::Defines,
            "ryo_html::domain::walked_values::service::WalkedValuesService.defines_rows",
        ),
        (
            Relation::Prose,
            "ryo_html::domain::walked_values::service::WalkedValuesService.prose_rows",
        ),
        (
            Relation::Reference,
            "ryo_html::domain::walked_values::service::WalkedValuesService.reference_rows",
        ),
    ];
    let cases = [
        (
            "<section id='start'><h1>Title</h1><p>See <a href='a'>link</a>.</p></section>",
            [2, 2, 2, 1],
        ),
        ("<script>silent()</script>", [1, 0, 0, 0]),
    ];
    for (source, expected) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.html"),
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
        let events = log.snapshot()?;
        assert_all_points_lifo_balanced(&events);
        let actual: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Enter(name) if writers.iter().any(|(_, point)| point == name) => Some(*name),
                Event::Enter(_) | Event::Leave(..) => None,
            })
            .collect();
        let ordered: Vec<_> = writers
            .into_iter()
            .zip(expected)
            .flat_map(|((_, point), rows)| std::iter::repeat_n(point, 2 * (rows + 1)))
            .collect();
        assert_eq!(
            actual, ordered,
            "one pull per yield and terminal per traversal for {source}"
        );
    }
    Ok(())
}

/// Only a relative document base needs path resolution during base selection.
/// The URL attributes on both local bases also resolve when emitting links.
fn assert_base_resolution(events: &[Event]) {
    const BASE: &str = "ryo_html::domain::bases::service::BasesService.based";
    const RESOLVE: &str =
        "ryo_language::author::concepts::targets::service::TargetsService.resolve_target";
    let seen = events
        .iter()
        .filter(|event| {
            let (Event::Enter(name) | Event::Leave(name, _)) = event;
            matches!(*name, BASE | RESOLVE)
        })
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            Event::Enter(BASE),
            Event::Leave(BASE, 0),
            Event::Enter(BASE),
            Event::Leave(BASE, 0),
            Event::Enter(BASE),
            Event::Leave(BASE, 0),
            Event::Enter(BASE),
            Event::Enter(RESOLVE),
            Event::Leave(RESOLVE, 0),
            Event::Leave(BASE, 0),
            // The relative href is itself a reference in the DOM.
            Event::Enter(RESOLVE),
            Event::Leave(RESOLVE, 0),
            Event::Enter(BASE),
            Event::Leave(BASE, 0),
            // A fragment refers to the current document and selects no new base.
            Event::Enter(RESOLVE),
            Event::Leave(RESOLVE, 0),
        ],
        "one nested base resolution and two local references on the selected recorder"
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
