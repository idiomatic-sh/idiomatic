//! Instrumentation points integration test: verifies `ryo_markdown::linked(log)` enters and leaves
//! every Markdown point (`markdown.walk.syntax`, `markdown.walk.finished`) in LIFO pairs.

use super::contract::EmptyProject;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, Instruments, LanguageNaming, MeasurementCount,
    NoteRequest, OutcomeName, PointName, Relation, RelationNeeds, SourcePath, Symbols,
    VisitRequest, WalkRequest,
};
use std::sync::{Arc, Mutex};

/// Declared provider point names emitted by `ryo_markdown`.
const MARKDOWN_POINTS: [&str; 2] = ["markdown.walk.syntax", "markdown.walk.finished"];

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
    let log = PointLog::default();
    let linked = ryo_markdown::linked(log.clone())
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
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
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Wanted,
            },
            needs: RelationNeeds(&[Relation::Prose, Relation::Defines]),
            named: &[],
            project: &project,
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
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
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
