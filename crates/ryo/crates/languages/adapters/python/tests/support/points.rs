//! Telemetry contract for `ryo_python`: every `PythonPoint` enters and leaves paired and records
//! its associated measurement counts when exercised through `linked(kit)`.

use ryo_language::{
    ByteSlice, Bytes, Demand, FieldRequest, FileId, FilePath, FileProject, FileTree,
    GivenProjectInventory, Instruments, LanguageNaming, ManifestFile, ManifestText,
    MeasurementCount, NoteRequest, ObservedEntries, ObservedEntryState, OutcomeName, PointName,
    ProjectFileRows, ProjectRequest, ProjectSearchScope, Relation, RelationNeeds, Repository,
    RootPath, SourcePath, Symbols, VisitRequest, WalkRequest,
};

use super::table_fill::ColumnSink;
use ryo_python::PythonPoint;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Recorded telemetry state shared between a kit and assertions.
#[derive(Debug, Default)]
struct Recorded {
    /// Ordered enter events.
    entered: Vec<&'static str>,
    /// Ordered leave events.
    left: Vec<&'static str>,
    /// Accumulated measurement counts by counter name.
    counts: BTreeMap<&'static str, u64>,
}

/// Shared recording `Instruments` implementation for verifying `PythonPoint` pairs and counts.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared log protected by a mutex.
    state: Arc<Mutex<Recorded>>,
}

impl PointLog {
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
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.entered.push(name);
        name
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.left.push(start);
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
fn exercise_walk_points(language: &ryo_language::LanguageConnection) {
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
        let _answer = file.facts.fill(
            Relation::Defines,
            &Demand::Exists,
            file.fact_words,
            &mut sink,
        );
        assert_eq!(
            sink.puts,
            sink.columns.len(),
            "every put column should be stored"
        );
        assert!(
            sink.takes >= sink.puts,
            "columns should be taken before or with puts"
        );
        sink.recycle();
    });
    assert!(walked.is_ok(), "walk should succeed: {walked:?}");
}

/// Verifies every `PythonPoint` enters and leaves paired with non-zero measurements.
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

    exercise_walk_points(&language);

    // Exercise ProjectManifest and ProjectContext.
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
        given_inventory: GivenProjectInventory::default(),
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

    let all_points = [
        PythonPoint::WalkSyntax,
        PythonPoint::WalkFinished,
        PythonPoint::WalkModel,
        PythonPoint::ProjectManifest,
        PythonPoint::ProjectContext,
    ];
    for point in all_points {
        let enters = log.enters(point);
        let leaves = log.leaves(point);
        assert!(
            enters >= 1_usize,
            "expected PythonPoint::{point:?} to enter at least once, got {enters}"
        );
        assert_eq!(
            enters, leaves,
            "expected PythonPoint::{point:?} enters ({enters}) == leaves ({leaves})"
        );
    }
    assert!(
        log.total_count("elements") >= 1_u64,
        "expected elements count >= 1"
    );
    assert!(
        log.total_count("strings") >= 1_u64,
        "expected strings count >= 1"
    );
    assert!(
        log.total_count("manifests") >= 1_u64,
        "expected manifests count >= 1"
    );
}
