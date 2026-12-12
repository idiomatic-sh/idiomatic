//! Instrumentation points integration checks: verifies every `TypescriptPoint` is entered and left
//! in LIFO pairs across TypeScript, embedded Vue/Svelte, project resolution, and declined walks.

use super::tables_fake::Collect;
use ryo_language::{
    ByteSlice, Bytes, FieldRequest, FileId, FilePath, FileTree, GivenProjectInventory, Instruments,
    LanguageNaming, ManifestFile, ManifestText, MeasurementCount, NoteRequest, ObservedEntries,
    OutcomeName, PointName, ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath,
    SourcePath, Symbols, VisitRequest, WalkRequest, WordRequest,
};
use ryo_typescript::TypescriptPoint;
use std::sync::{Arc, Mutex};

/// One instrumentation lifecycle event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Entered a point.
    Enter(PointName),
    /// Left a point.
    Leave(PointName),
}

/// Thread-safe instrumentation recorder verifying LIFO balance and point coverage.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Recorded enter/leave sequence.
    events: Arc<Mutex<Vec<Event>>>,
}

impl PointLog {
    /// Returns a snapshot of all recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log mutex poisoned: {err}"))
    }
}

impl Instruments for PointLog {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(point));
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Asserts that `events` forms properly nested LIFO enter/leave pairs with zero dangling spans.
fn assert_all_points_paired(events: &[Event]) {
    let mut stack: Vec<PointName> = Vec::new();
    for event in events {
        match event {
            Event::Enter(point) => stack.push(*point),
            Event::Leave(point) => {
                let popped = stack.pop();
                assert_eq!(
                    popped,
                    Some(*point),
                    "instrumentation leave({point:?}) mismatched open stack top {popped:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrumentation points left on stack: {stack:?}"
    );
}

/// Verifies that a declined/error walk path leaves zero unbalanced instrument spans.
fn check_declined_walk_balanced<R>(
    reader: &mut R,
    tree: &mut FileTree,
    symbols: &mut Symbols,
    log: &PointLog,
) -> Result<(), String>
where
    R: ryo_language::NumberedReader + ?Sized,
{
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
    let declined = reader.visit(bad_visit, tree, symbols, &mut |_file, _syms| {});
    assert!(
        declined.is_err(),
        "non-TypeScript file must return Err from walk"
    );
    let after_error = log.snapshot()?;
    assert_all_points_paired(&after_error);
    Ok(())
}

/// A host dispatches its own extractor once, and ordinary TypeScript dispatches neither.
fn assert_embedded_blocks(events: &[Event]) {
    let blocks = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(point) if <&str>::from(*point).ends_with(".blocks") => {
                Some(<&str>::from(*point))
            }
            Event::Enter(_) | Event::Leave(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        blocks,
        [
            "ryo_typescript::outbound::embedded::adapters::vue::adapter::EmbeddedVueAdapter.blocks",
            "ryo_typescript::outbound::embedded::adapters::svelte::adapter::EmbeddedSvelteAdapter.blocks",
        ],
        "each embedded host must dispatch exactly once on the linked kit"
    );
}

/// Runs the `TypescriptPoint` instrumentation check across TypeScript, Vue, Svelte, project, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let log = PointLog::default();
    let linked = ryo_typescript::linked(log.clone())
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;

    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 4] = [
        ("src/index.ts", b"import { helper } from './helper';\nexport function run(): number { return helper(); }\n"),
        ("src/helper.ts", b"export function helper(): number { return 1; }\n"),
        ("src/App.vue", b"<template><p>hi</p></template>\n<script lang=\"ts\">\nexport const x: number = 1;\n</script>\n"),
        ("src/Card.svelte", include_bytes!("../fixtures/relations/embedded/input.svelte")),
    ];
    let mut notes = Vec::with_capacity(sources.len() + 1);
    notes.push(Bytes::default());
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
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        let mut captured = Bytes::default();
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                captured = file.notes.clone();
            })
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
        notes.push(captured);
    }

    let manifest_text = r#"{"name":"demo"}"#;
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let manifests = [ManifestFile {
        path: FilePath::from("package.json".to_owned()),
        text: ManifestText::from(manifest_text.to_owned()),
    }];
    let files = [
        FilePath::from("package.json".to_owned()),
        FilePath::from("src/index.ts".to_owned()),
        FilePath::from("src/helper.ts".to_owned()),
        FilePath::from("src/App.vue".to_owned()),
        FilePath::from("src/Card.svelte".to_owned()),
    ];
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(Bytes::as_slice).collect();
    let wanted = [
        Relation::SourceDependency,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let req = ProjectRequest {
        root: &root,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &manifests,
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    let mut proj_symbols = Symbols::default();
    let mut out = Collect::default();
    let resolved = linked
        .project()
        .project(&req, &mut proj_symbols, &mut out)
        .map_err(|err| format!("project resolution failed: {err}"))?;
    assert!(
        resolved.refused.is_empty(),
        "demo package.json must not be refused: {:?}",
        resolved.refused
    );

    let events = log.snapshot()?;
    assert_all_points_paired(&events);
    assert_embedded_blocks(&events);
    for expected in [
        PointName::from(TypescriptPoint::WalkRecognize),
        PointName::from(TypescriptPoint::WalkSyntax),
        PointName::from(TypescriptPoint::WalkFinished),
    ] {
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Enter(point) if *point == expected)),
            "expected TypescriptPoint {expected:?} to be entered during walks"
        );
    }
    check_declined_walk_balanced(&mut *reader, &mut tree, &mut symbols, &log)?;
    Ok(())
}
