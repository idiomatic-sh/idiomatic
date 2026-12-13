//! Instrumentation points integration test: verifies `ryo_json::linked(log)` enters and leaves
//! every `JsonPoint` variant (`WalkSyntax`, `WalkFinished`) in strict LIFO pairs, including on
//! declined paths.

use ryo_json::JsonPoint;
use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageNaming, MeasurementCount, NoteRequest,
    OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use std::sync::{Arc, Mutex};

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Verifies that every `JsonPoint` variant was entered and left in strict LIFO balance.
fn assert_all_points_lifo_balanced(events: &[Event]) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => stack.push(name),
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
    for point in [JsonPoint::WalkSyntax, JsonPoint::WalkFinished] {
        let name = <&str>::from(PointName::from(point));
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

/// Runs the `JsonPoint` instrumentation check across valid, JSONC, syntax-error, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    check_vocabulary()?;
    let log = PointLog::default();
    let linked =
        ryo_json::linked(log.clone()).map_err(|err| format!("ryo_json::linked failed: {err}"))?;
    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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

    let declined_visit = VisitRequest {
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
    let declined = reader.visit(declined_visit, &mut tree, &mut symbols, &mut |_f, _s| {});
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

/// The selected grammar records inside vocabulary assembly on the same kit.
fn check_vocabulary() -> Result<(), String> {
    const VOCABULARY: &str = "ryo_json::inbound::use_cases::walk::service::vocabulary";
    const KINDS: &str = "ryo_json::domain::syntax::service::kind_names";
    let log = PointLog::default();
    let linked = ryo_json::linked(log.clone()).map_err(|err| err.to_string())?;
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
