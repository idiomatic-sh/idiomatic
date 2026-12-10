//! Instrumentation points integration test: verifies `ryo_toml::linked(log)` enters and leaves
//! every TOML measuring point (`toml.walk.syntax`, `toml.walk.finished`) in balanced LIFO pairs.

use super::contract::EmptyProject;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, Instruments, LanguageNaming, MeasurementCount,
    NoteRequest, OutcomeName, PointName, Relation, RelationNeeds, SourcePath, Symbols,
    VisitRequest, WalkRequest,
};
use std::sync::{Arc, Mutex};

/// Declared provider point names emitted by `ryo_toml`.
const PROVIDER_POINTS: [&str; 2] = ["toml.walk.syntax", "toml.walk.finished"];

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

/// Verifies strict LIFO nesting and exact pairing across all recorded events, and that every
/// declared TOML point was entered `expected_runs` times.
fn assert_lifo_and_paired(events: &[Event], expected_runs: usize) {
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match *event {
            Event::Enter(name) => stack.push(name),
            Event::Leave(name, count) => {
                assert!(count < usize::MAX, "invalid count len");
                let top = stack.pop();
                assert_eq!(
                    top,
                    Some(name),
                    "unbalanced LIFO leave for {name}; stack top was {top:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed measurement spans left on stack: {stack:?}"
    );
    for name in PROVIDER_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| matches!(ev, Event::Leave(recorded, _) if *recorded == name))
            .count();
        assert_eq!(
            enters, expected_runs,
            "expected point {name} to be entered {expected_runs} time(s), saw {enters}"
        );
        assert_eq!(
            enters, leaves,
            "point {name} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Runs the TOML instrumentation points check across valid and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let log = PointLog::default();
    let linked =
        ryo_toml::linked(log.clone()).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let sources: [(&str, &[u8]); 2] = [
        (
            "Cargo.toml",
            b"[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("Cargo.lock", b"version = 4\n\n[[package]]\nname = \"a\"\n"),
    ];
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                source: ByteSlice::from(*bytes),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Wanted,
            },
            needs: RelationNeeds(&[Relation::Entry, Relation::Mapping]),
            named: &[],
            project: &project,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |_file, _syms| {})
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
    }

    let after_valid = log.snapshot()?;
    assert_lifo_and_paired(&after_valid, sources.len());

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.rs"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"fn main() {}\n"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
    };
    let declined = reader.visit(bad_visit, &mut tree, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-TOML file must return Err from walk");
    let after_declined = log.snapshot()?;
    assert_lifo_and_paired(&after_declined, sources.len());
    Ok(())
}
