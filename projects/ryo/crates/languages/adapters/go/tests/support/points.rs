//! Instrumentation points integration test: verifies `ryo_go::linked(log)` enters and leaves
//! every `GoPoint` variant (`WalkSyntax`, `WalkTree`, `WalkFinished`) in strict LIFO pairs across
//! Go source walks, `go.mod` walks, and declined walks.

use ryo_go::GoPoint;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, Instruments, LanguageNaming, MeasurementCount,
    NoteRequest, OutcomeName, PointName, SourcePath, Symbols, VisitRequest, WalkRequest,
    WordRequest,
};
use std::sync::{Arc, Mutex};

/// One recorded enter or leave event.
#[derive(Clone, Debug)]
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

/// Verifies strict LIFO nesting and that every `GoPoint` variant was entered and left in pairs.
fn assert_all_points_paired(events: &[Event]) {
    const DISCOVER: &str = "ryo_go::domain::tree_shapes::service::TreeShapesService.find_into";
    const ORDER: &str = "ryo_go::domain::pieces::service::PieceArranger.arrange";
    let passes: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(name) if *name == DISCOVER || *name == ORDER => Some(*name),
            Event::Enter(_) | Event::Leave(..) => None,
        })
        .collect();
    assert_eq!(
        passes,
        [DISCOVER, ORDER, DISCOVER, ORDER],
        "one discovery and ordering per Go source, none for manifests or declined paths"
    );
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match event {
            Event::Enter(name) => stack.push(name),
            Event::Leave(name, _) => {
                let popped = stack.pop();
                assert_eq!(
                    popped,
                    Some(*name),
                    "LIFO point balance violated: left {name}, expected {popped:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrument points remained open: {stack:?}"
    );

    for point in [
        GoPoint::WalkSyntax,
        GoPoint::WalkTree,
        GoPoint::WalkFinished,
    ] {
        let name = <&str>::from(PointName::from(point));
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| {
                matches!(ev, Event::Leave(recorded, count) if *recorded == name && *count < usize::MAX)
            })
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

/// Runs the `GoPoint` instrumentation check across `.go`, `go.mod`, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let log = PointLog::default();
    let linked =
        ryo_go::linked(log.clone()).map_err(|err| format!("ryo_go::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 3] = [
        (
            "go.mod",
            b"module example.com/demo\n\nrequire example.com/lib v1.0.0\n",
        ),
        (
            "main.go",
            b"package main\n\nimport \"example.com/demo/helper\"\n\nfunc main() { helper.Run() }\n",
        ),
        ("helper/helper.go", b"package helper\n\nfunc Run() {}\n"),
    ];
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: file_id,
                source: ByteSlice::from(*bytes),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
    }

    let events = log.snapshot()?;
    assert_all_points_paired(&events);

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.py"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"def f(): pass\n"[..]),
            fields: FieldRequest::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-Go file must return Err from walk");
    let after_error = log.snapshot()?;
    assert_all_points_paired(&after_error);
    Ok(())
}
