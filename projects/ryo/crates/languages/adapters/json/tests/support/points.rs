//! Verifies that the instrumented provider enters and leaves
//! every JSON point in strict LIFO pairs, including on
//! declined paths.

use super::observe::Observe as _;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::sync::{Arc, Mutex};

/// File views must open inside the worker's publication span.
const VIEW_OPEN: &str = "ryo_json::domain::file_view::service::FileViewService.open";

/// Expected JSON measurement point names.
const EXPECTED_POINTS: &[&str] = &["json.walk.syntax", "json.walk.finished", VIEW_OPEN];

/// One recorded enter or leave event.
#[derive(Clone, Debug)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count length.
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

/// Verifies that every JSON point was entered and left in strict LIFO balance.
fn assert_all_points_lifo_balanced(events: &[Event]) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => {
                if name == VIEW_OPEN {
                    assert_eq!(
                        stack.last(),
                        Some(&"json.walk.finished"),
                        "view opened outside the publication span"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, count) => {
                assert!(count < usize::MAX, "leave count overflowed for {name}");
                let top = stack.pop();
                assert_eq!(
                    top,
                    Some(name),
                    "LIFO point mismatch: left {name} while top of stack was {top:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrumentation points remained on stack: {stack:?}"
    );
    for &name in EXPECTED_POINTS {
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

/// Runs the JSON instrumentation check across valid, JSONC, syntax-error, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let log = PointLog::default();
    let linked = super::contract::provider(log.clone())
        .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();

    // The source point predates reader injection. Count it per file to catch bypasses and duplicates.
    let prefix_reads = |events: &[Event]| {
        events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter("language.source.prefix")))
            .count()
    };
    let mut visited = 0;
    for (idx, (path, bytes)) in [
        ("package.json", &b"{\"name\": \"demo\"}\n"[..]),
        ("tsconfig.json", &b"// comment\n{\"strict\": true,}\n"[..]),
        ("broken.json", &b"{\"a\": ]"[..]),
    ]
    .iter()
    .enumerate()
    {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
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

    let declined_visit = VisitRequest {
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
    let declined = reader.visit(declined_visit, &mut symbols, &mut |_f, _s| {});
    assert!(
        declined.is_err(),
        "non-JSON file under Detected must return Err from walk"
    );
    let after_error = log.snapshot()?;
    assert_eq!(
        prefix_reads(&after_error),
        visited,
        "declined path must not read a prefix"
    );
    assert_all_points_lifo_balanced(&after_error);
    Ok(())
}
