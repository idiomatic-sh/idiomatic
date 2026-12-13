//! Instrumentation points integration test: verifies `ryo_html::linked(log)` enters and leaves
//! every HTML point (`html.walk.syntax`, `html.walk.finished`) in strict LIFO balanced pairs.

use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageNaming, MeasurementCount, NoteRequest,
    OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use std::sync::{Arc, Mutex};

/// Expected HTML instrumentation point literals.
const EXPECTED_POINTS: [&str; 2] = ["html.walk.syntax", "html.walk.finished"];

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
            Event::Enter(name) => stack.push(name),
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
    check_vocabulary()?;
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked =
        ryo_html::linked(log.clone()).map_err(|err| format!("ryo_html::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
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
    use super::{contract::all_columns, tables_fake::ColumnSink};
    use ryo_language::{Catalog as _, CatalogService, FactAnswer, FillExtent, Relation};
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
        let linked = ryo_html::linked(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.html"),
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
            .flat_map(|(_, point)| [point, point])
            .collect();
        assert_eq!(actual, ordered, "one writer per request for {source}");
    }
    Ok(())
}

/// Only the relative document base has a path requiring repository resolution.
fn assert_base_resolution(events: &[Event]) {
    const BASE: &str = "ryo_html::domain::bases::service::BaseReader.based";
    const RESOLVE: &str =
        "ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target";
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
            Event::Enter(BASE),
            Event::Leave(BASE, 0),
        ],
        "the linked walk must lend its kit exactly once while resolving the relative base"
    );
}

/// The selected grammar records inside vocabulary assembly on the same kit.
fn check_vocabulary() -> Result<(), String> {
    const VOCABULARY: &str = "ryo_html::inbound::use_cases::walk::service::vocabulary";
    const KINDS: &str = "ryo_html::domain::syntax::service::kind_names";
    let log = PointLog::default();
    let linked = ryo_html::linked(log.clone()).map_err(|err| err.to_string())?;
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
