//! Telemetry contract for `ryo_python`: verifies strict LIFO `(seq, name)` span nesting,
//! empty open-span stack after both happy-path and error-path calls (parse errors, `Unsupported`,
//! malformed manifests, `ProjectContext` errors), and non-zero measurement counts including `consulted`.

use super::table_fill::ColumnSink;
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FieldRequest, FileId, FilePath, FileProject, FileTree,
    GivenProjectInventory, Instruments, LanguageNaming, ManifestFile, ManifestText,
    MeasurementCount, NoteRequest, ObservedEntries, ObservedEntryState, OutcomeName, PointName,
    ProjectError, ProjectFileRows, ProjectInventoryCompleteness, ProjectRequest,
    ProjectSearchScope, Relation, RelationNeeds, Repository, RootPath, SourcePath, Symbols,
    VisitRequest, WalkError, WalkRequest,
};
use ryo_python::PythonPoint;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// LIFO span token returned by `PointLog::enter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpanToken {
    /// Monotonic sequence number for strict LIFO pairing checks.
    seq: u64,
    /// Point name entered.
    name: &'static str,
}

/// Recorded telemetry state shared between a kit and assertions.
#[derive(Debug, Default)]
struct Recorded {
    /// Next span sequence id.
    next_seq: u64,
    /// Currently open spans in LIFO order.
    open: Vec<SpanToken>,
    /// LIFO pairing violations detected during `leave`.
    violations: Vec<String>,
    /// Ordered enter events.
    entered: Vec<&'static str>,
    /// Ordered leave events.
    left: Vec<&'static str>,
    /// Parent point name observed at each enter (verifying nesting like `WalkSyntax ⊃ WalkFinished`).
    parents: Vec<(&'static str, Option<&'static str>)>,
    /// Accumulated measurement counts by counter name.
    counts: BTreeMap<&'static str, u64>,
}

/// Shared recording `Instruments` implementation verifying strict LIFO token pairing and counts.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared log protected by a mutex.
    state: Arc<Mutex<Recorded>>,
}

impl PointLog {
    /// Clears recorded history while asserting no unclosed spans or LIFO violations exist.
    fn assert_balanced_and_reset(&self, label: &str) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(
            guard.open.is_empty(),
            "{label}: unclosed telemetry spans remained open: {:?}",
            guard.open
        );
        assert!(
            guard.violations.is_empty(),
            "{label}: LIFO span pairing violations: {:?}",
            guard.violations
        );
        guard.entered.clear();
        guard.left.clear();
        guard.parents.clear();
        guard.counts.clear();
    }

    /// Counts how many times `point` entered.
    fn enters(&self, point: PythonPoint) -> usize {
        let wanted = <&str>::from(PointName::from(point));
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.entered.iter().filter(|name| **name == wanted).count()
    }

    /// Counts how many times `point` left.
    fn leaves(&self, point: PythonPoint) -> usize {
        let wanted = <&str>::from(PointName::from(point));
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.left.iter().filter(|name| **name == wanted).count()
    }

    /// Returns whether `child` was entered directly inside `parent`.
    fn entered_inside(&self, child: PythonPoint, parent: PythonPoint) -> bool {
        let child_name = <&str>::from(PointName::from(child));
        let parent_name = <&str>::from(PointName::from(parent));
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.parents.iter().any(|&(entry_child, entry_parent)| {
            entry_child == child_name && entry_parent == Some(parent_name)
        })
    }

    /// Returns total recorded count for `name`.
    fn total_count(&self, name: &str) -> u64 {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.counts.get(name).copied().unwrap_or(0_u64)
    }
}

impl Instruments for PointLog {
    type Start = SpanToken;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.next_seq = guard.next_seq.saturating_add(1_u64);
        let token = SpanToken {
            seq: guard.next_seq,
            name,
        };
        let parent = guard.open.last().map(|top| top.name);
        guard.open.push(token);
        guard.entered.push(name);
        guard.parents.push((name, parent));
        token
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match guard.open.pop() {
            Some(top) if top == start => {}
            other => {
                guard
                    .violations
                    .push(format!("expected LIFO top {start:?}, popped {other:?}"));
            }
        }
        guard.left.push(start.name);
        for item in counts {
            let key = <&str>::from(item.name);
            let entry = guard.counts.entry(key).or_insert(0_u64);
            *entry = entry.saturating_add(u64::from(item.value));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty project bridge for standalone walks.
#[derive(Clone, Debug, Default)]
struct EmptyProject {
    /// Empty search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Exercises `WalkSyntax`, `WalkFinished`, and `WalkModel` telemetry points on `language`.
fn exercise_walk_points(language: &ryo_language::LanguageConnection, log: &PointLog) {
    let mut reader = language.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let source =
        b"from __future__ import annotations\n\ndef f(x: 'int') -> 'str':\n    return str(x)\n";
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("pkg/mod.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&source[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&[Relation::Defines, Relation::Resolves]),
        named: &[],
        project: &project,
    };
    let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let answer = file.facts.fill(
            Relation::Defines,
            &Demand::Exists,
            file.fact_words,
            &mut sink,
        );
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "points walk Defines fill must answer: {answer:?}"
        );
        sink.recycle();
    });
    assert!(walked.is_ok(), "walk should succeed: {walked:?}");
    assert!(
        log.entered_inside(PythonPoint::WalkFinished, PythonPoint::WalkSyntax),
        "WalkFinished must nest strictly inside WalkSyntax"
    );
    assert!(
        log.enters(PythonPoint::WalkModel) >= 1_usize,
        "WalkModel must enter when string annotations are evaluated"
    );
    assert!(
        log.total_count("elements") >= 1_u64,
        "expected elements count >= 1"
    );
    assert!(
        log.total_count("strings") >= 1_u64,
        "expected strings count >= 1"
    );
    log.assert_balanced_and_reset("happy walk");
    exercise_walk_error_points(&mut *reader, &mut tree, &mut symbols, &project, log);
}

/// Exercises error-path span balancing for parse-error and unsupported walk requests.
fn exercise_walk_error_points(
    reader: &mut dyn ryo_language::NumberedReader,
    tree: &mut FileTree,
    symbols: &mut Symbols,
    project: &EmptyProject,
    log: &PointLog,
) {
    // Error path 1: parse-error Python source still pairs WalkSyntax and WalkFinished in LIFO order.
    let broken_req = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("pkg/broken.py"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(&b"def broken(:\n    pass\n"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[Relation::SyntaxError]),
        named: &[],
        project,
    };
    let broken_walked = reader.visit(broken_req, tree, symbols, &mut |_file, _syms| {});
    assert!(
        broken_walked.is_ok(),
        "parse-error walk should complete with diagnostics: {broken_walked:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkSyntax),
        1_usize,
        "parse-error walk should enter WalkSyntax once"
    );
    assert_eq!(
        log.leaves(PythonPoint::WalkSyntax),
        1_usize,
        "parse-error walk should leave WalkSyntax once"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkFinished),
        1_usize,
        "parse-error walk should enter WalkFinished once"
    );
    assert_eq!(
        log.leaves(PythonPoint::WalkFinished),
        1_usize,
        "parse-error walk should leave WalkFinished once"
    );
    log.assert_balanced_and_reset("parse-error walk");

    // Error path 2: Unsupported file returns Err(WalkError::Unsupported) before entering any span.
    let unsupported_req = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("README.md"),
            file: FileId::from(2_u32),
            source: ByteSlice::from(&b"# readme\n"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project,
    };
    let unsupported = reader.visit(unsupported_req, tree, symbols, &mut |_, _| {});
    assert_eq!(
        unsupported,
        Err(WalkError::Unsupported),
        "non-Python file must return WalkError::Unsupported"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkSyntax),
        0_usize,
        "Unsupported must return before entering WalkSyntax"
    );
    log.assert_balanced_and_reset("unsupported walk");
}

/// Exercises `ProjectManifest` and `ProjectContext` across happy and error paths.
fn exercise_project_points(language: &ryo_language::LanguageConnection, log: &PointLog) {
    // Happy path: valid manifest + complete Given inventory recording consulted markers.
    let project_request = ProjectRequest {
        root: RootPath::from(".".to_owned()),
        repository: Repository::Given,
        files: vec![
            FilePath::from("pkg/__init__.py".to_owned()),
            FilePath::from("pkg/mod.py".to_owned()),
            FilePath::from("pyproject.toml".to_owned()),
        ],
        manifests: vec![ManifestFile {
            path: FilePath::from("pyproject.toml".to_owned()),
            text: ManifestText::from(
                "[project]\nname = \"demo\"\nversion = \"0.1.0\"\ndependencies = [\"requests>=2\"]\n"
                    .to_owned(),
            ),
        }],
        notes: vec![Bytes::default(); 3_usize],
        wanted: vec![
            Relation::PackageDependency,
            Relation::ModuleIdentity,
            Relation::ManifestDiagnostic,
        ],
        observed_entries: ObservedEntries::new(Vec::new()),
        given_inventory: GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        },
        search_scope: ProjectSearchScope::default(),
    };
    let mut project_symbols = Symbols::default();
    let mut out = ProjectFileRows::new();
    let resolved = language
        .project()
        .project(&project_request, &mut project_symbols, &mut out);
    assert!(
        resolved.is_ok(),
        "project resolve should succeed: {resolved:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectManifest),
        1_usize,
        "happy project should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectManifest),
        1_usize,
        "happy project should leave ProjectManifest once"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectContext),
        1_usize,
        "happy project should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectContext),
        1_usize,
        "happy project should leave ProjectContext once"
    );
    assert!(
        log.total_count("manifests") >= 1_u64,
        "expected manifests count >= 1"
    );
    assert!(
        log.total_count("consulted") >= 1_u64,
        "expected consulted count >= 1 for Given markers"
    );
    log.assert_balanced_and_reset("happy project");
    exercise_project_error_points(language, log);
}

/// Exercises error-path span balancing for malformed manifests and invalid disk-root context.
fn exercise_project_error_points(language: &ryo_language::LanguageConnection, log: &PointLog) {
    // Error path 3: bad manifest still balances ProjectManifest cleanly.
    let bad_manifest_req = ProjectRequest {
        root: RootPath::from(".".to_owned()),
        repository: Repository::Given,
        files: vec![FilePath::from("pyproject.toml".to_owned())],
        manifests: vec![ManifestFile {
            path: FilePath::from("pyproject.toml".to_owned()),
            text: ManifestText::from("[project\nbroken toml".to_owned()),
        }],
        notes: vec![Bytes::default()],
        wanted: vec![Relation::PackageDependency, Relation::ManifestDiagnostic],
        observed_entries: ObservedEntries::new(Vec::new()),
        given_inventory: GivenProjectInventory::default(),
        search_scope: ProjectSearchScope::default(),
    };
    let mut bad_syms = Symbols::default();
    let mut bad_out = ProjectFileRows::new();
    let bad_res = language
        .project()
        .project(&bad_manifest_req, &mut bad_syms, &mut bad_out);
    assert!(
        bad_res.is_ok(),
        "malformed manifest should record refusal without failing project(): {bad_res:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectManifest),
        1_usize,
        "bad manifest should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectManifest),
        1_usize,
        "bad manifest should leave ProjectManifest once"
    );
    log.assert_balanced_and_reset("bad manifest");

    // Error path 4: ProjectContext error (NUL byte in disk root) balances ProjectContext before returning Err.
    let bad_ctx_req = ProjectRequest {
        root: RootPath::from("invalid\0disk-root".to_owned()),
        repository: Repository::Disk,
        files: vec![FilePath::from("pkg/mod.py".to_owned())],
        manifests: Vec::new(),
        notes: vec![Bytes::default()],
        wanted: vec![Relation::ModuleIdentity],
        observed_entries: ObservedEntries::new(Vec::new()),
        given_inventory: GivenProjectInventory::default(),
        search_scope: ProjectSearchScope::default(),
    };
    let mut ctx_syms = Symbols::default();
    let mut ctx_out = ProjectFileRows::new();
    let ctx_err = language
        .project()
        .project(&bad_ctx_req, &mut ctx_syms, &mut ctx_out);
    assert!(
        matches!(ctx_err, Err(ProjectError::Context { .. })),
        "invalid disk root must return ProjectError::Context: {ctx_err:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectContext),
        1_usize,
        "project context error should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectContext),
        1_usize,
        "project context error should leave ProjectContext once"
    );
    log.assert_balanced_and_reset("project context error");
}

/// Verifies every `PythonPoint` enters and leaves in strict LIFO order across happy and error paths.
pub(crate) fn run() {
    let log = PointLog::default();
    let language = ryo_python::linked(log.clone());
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    let Ok(language) = language else {
        return;
    };

    exercise_walk_points(&language, &log);
    exercise_project_points(&language, &log);
}
