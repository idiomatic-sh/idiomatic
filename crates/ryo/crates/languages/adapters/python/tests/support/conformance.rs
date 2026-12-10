//! Conformance contract verification for `ryo_python`:
//! - Every relation Python answers (`Coverage::Answers`) has a fixture directory under
//!   `tests/fixtures/relations/<snake_case>` with input file(s) and produces rows without error.
//! - Python's named relation `indent-region` is declared in `named_declarations()` and emits exact
//!   rows matching `tests/fixtures/relations/indent_region/input.py`.
//! - All 8 project/manifest relations (`AnalyzedSource`, `FilePackage`, `ManifestDiagnostic`,
//!   `ModuleIdentity`, `PackageDependency`, `ProjectNamespaceMembership`, `SourceDependency`,
//!   `WorkspaceMember`) emit rows from `tests/fixtures/manifests/{workspace,invalid-project}`.
//! - `linked_with_settings` / `register` / `register_with_settings` accept every `PythonTargetVersion`
//!   and change `configuration_identity()` cleanly.

use ryo_language::{
    ByteSlice, Bytes, Catalog as _, CatalogService, CellKind, Cells as _, CellsService,
    ColumnNumber, ColumnSet, Coverage, Demand, EntryObservation, FactAnswer, FieldRequest, FileId,
    FilePath, FileProject, FileRelation, FileRows, FileTree, GivenProjectInventory, Instruments,
    LanguageNaming, LanguageRegistration, Lookup as _, ManifestFile, ManifestText,
    MeasurementCount, Missing, NamedRequest, NoteRequest, NumberedWalk, ObservedEntries,
    ObservedEntryState, OutcomeName, PointName, ProjectEntries, ProjectRequest, ProjectSearchScope,
    ProjectUse, Recognition, Relation, RelationNeeds, ReportText, Repository, RootPath, Rows,
    SourcePath, Symbols, TableFill, TextId, TreeRead as _, Value, VisitRequest, WalkRequest,
    name_ref_literal,
};

use super::table_fill::ColumnSink;
use ryo_python::settings::parser_settings::value::PythonParserSettings;
use ryo_python::settings::types::PythonTargetVersion;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Counts rows emitted per catalog relation by `ProjectEngine::project`.
#[derive(Default)]
struct CountingRowWriter {
    /// Row count per catalog relation.
    counts: BTreeMap<Relation, usize>,
}

/// Implements `Rows<Row>` for every admitted catalog relation on `CountingRowWriter`.
macro_rules! impl_counting_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<ryo_language::$row> for CountingRowWriter {
                fn write(&mut self, _row: ryo_language::$row) {
                    let entry = self.counts.entry(Relation::$variant).or_insert(0_usize);
                    *entry = entry.saturating_add(1_usize);
                }

                fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

                fn partial_at(
                    &mut self,
                    _file: FileId,
                    _report: ReportText<'_>,
                    _missing: Missing,
                ) {
                }
            }
        )* )*
    };
}

ryo_language::each_relation!(impl_counting_rows);

/// Silent `Instruments` kit for conformance tests.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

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

/// Minimal `LanguageRegistration` capturing the registered language name.
#[derive(Default)]
struct CapturingRegistrar {
    /// Registered names in call order.
    names: Vec<String>,
}

impl LanguageRegistration for CapturingRegistrar {
    type Registered = String;

    fn register<W, I, P>(
        &mut self,
        name: ryo_language::LanguageName,
        _build: ryo_language::LanguageBuild,
        _walk: NumberedWalk<W, I>,
        _project: P,
    ) -> Self::Registered
    where
        W: ryo_language::walk::interface::WalkUseCase,
        I: Instruments,
        P: ryo_language::connection::concepts::manifest::interface::ProjectEngine + 'static,
    {
        let label = format!("{name:?}");
        self.names.push(label.clone());
        label
    }
}

/// Converts a catalog `Relation` debug variant name (`PascalCase`) to fixture `snake_case` folder name.
fn relation_folder(relation: Relation) -> String {
    let pascal = format!("{relation:?}");
    let mut out = String::with_capacity(pascal.len() + 4_usize);
    for (idx, ch) in pascal.chars().enumerate() {
        if ch.is_uppercase() && idx > 0_usize {
            out.push('_');
        }
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

/// Lists every `input.*` file in `folder`, sorted.
fn inputs_in(folder: &Path) -> Vec<PathBuf> {
    if !folder.is_dir() {
        return Vec::new();
    }
    let entries = std::fs::read_dir(folder);
    assert!(
        entries.is_ok(),
        "cannot read fixture directory {}: {:?}",
        folder.display(),
        entries.err()
    );
    let Ok(entries) = entries else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|entry| {
            assert!(
                entry.is_ok(),
                "cannot read entry in {}: {:?}",
                folder.display(),
                entry.as_ref().err()
            );
            entry.ok().map(|dir_entry| dir_entry.path())
        })
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("input."))
        })
        .collect();
    out.sort();
    out
}

/// Recursively collects repository-relative file paths under `root`.
fn collect_files(root: &Path, current: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let entries = std::fs::read_dir(current);
    assert!(
        entries.is_ok(),
        "cannot read directory {}: {:?}",
        current.display(),
        entries.err()
    );
    let Ok(entries) = entries else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| {
            assert!(
                entry.is_ok(),
                "cannot read entry in {}: {:?}",
                current.display(),
                entry.as_ref().err()
            );
            entry.ok().map(|dir_entry| dir_entry.path())
        })
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file() {
            let rel = path.strip_prefix(root);
            assert!(
                rel.is_ok(),
                "{} is not under {}",
                path.display(),
                root.display()
            );
            let Ok(rel) = rel else {
                continue;
            };
            let rel_str = rel
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let bytes = std::fs::read(&path);
            assert!(bytes.is_ok(), "cannot read {}", path.display());
            if let Ok(bytes) = bytes {
                out.push((rel_str, bytes));
            }
        } else {
            // Skip non-regular entries.
        }
    }
}

/// Verifies every catalog relation Python answers has a passing fixture.
fn check_catalog_relation_fixtures(
    language: &ryo_language::LanguageConnection,
    relations_dir: &Path,
) {
    let walk = language.walk();
    let all = CatalogService.all();
    let project = EmptyProject::default();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();

    let mut checked_catalog = 0_usize;
    for &relation in all {
        if walk.coverage(relation) != Coverage::Answers {
            continue;
        }
        let folder_name = relation_folder(relation);
        let folder = relations_dir.join(&folder_name);
        let inputs = inputs_in(&folder);
        assert!(
            !inputs.is_empty(),
            "answered relation {relation:?} is missing input.* fixture(s) in {}",
            folder.display()
        );
        assert!(
            folder.join("expected.rs").is_file(),
            "answered relation {relation:?} is missing expected.rs in {}",
            folder.display()
        );

        let is_tree_backed = matches!(relation, Relation::SyntaxTree | Relation::SyntaxChild)
            || walk.projections().contains(&relation);
        let col_kinds = CatalogService.kinds(relation);
        let cols: Box<[ColumnNumber]> = (0..col_kinds.len())
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));

        let mut total_rows = 0_usize;
        for input_path in &inputs {
            let bytes = std::fs::read(input_path);
            assert!(bytes.is_ok(), "failed to read {}", input_path.display());
            let Ok(bytes) = bytes else {
                continue;
            };
            let file_name = input_path.file_name().map_or_else(
                || "input.py".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
            let rel_path = format!("{folder_name}/{file_name}");
            let request = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_path.as_str()),
                    file: FileId::from(0_u32),
                    source: ByteSlice::from(bytes.as_slice()),
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    fields: FieldRequest::Wanted,
                },
                needs: RelationNeeds(all),
                named: &[],
                project: &project,
            };
            let visited = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
                if is_tree_backed {
                    total_rows = total_rows.saturating_add(usize::from(file.tree.element_count()));
                } else {
                    let mut sink = ColumnSink::default();
                    let answer = file
                        .facts
                        .fill(relation, &demand, file.fact_words, &mut sink);
                    assert!(
                        !matches!(answer, FactAnswer::Refused(_)),
                        "answered relation {relation:?} refused fixture {rel_path}: {answer:?}"
                    );
                    let rows = sink.columns.first().map_or(0_usize, Vec::len);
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
                    total_rows = total_rows.saturating_add(rows);
                }
            });
            assert!(
                visited.is_ok(),
                "walk failed for {relation:?} fixture {rel_path}: {visited:?}"
            );
        }
        assert!(
            total_rows > 0_usize,
            "answered relation {relation:?} produced zero rows on its fixture(s)"
        );
        checked_catalog = checked_catalog.saturating_add(1_usize);
    }
    assert_eq!(
        checked_catalog, 52_usize,
        "expected 52 answered catalog relations (48 filled + 4 tree-backed), got {checked_catalog}"
    );
}

/// Decodes `(indent_text, start, end)` rows from an `indent-region` column sink.
fn decode_indent_rows(
    sink: &ColumnSink,
    words: &ryo_language::Dictionary,
    out: &mut Vec<(String, i64, i64)>,
) {
    let count = sink.columns.first().map_or(0_usize, Vec::len);
    for row in 0..count {
        let sym_word = sink
            .columns
            .get(2_usize)
            .and_then(|col| col.get(row))
            .copied();
        let start_word = sink
            .columns
            .get(3_usize)
            .and_then(|col| col.get(row))
            .copied();
        let end_word = sink
            .columns
            .get(4_usize)
            .and_then(|col| col.get(row))
            .copied();
        assert!(
            sym_word.is_some() && start_word.is_some() && end_word.is_some(),
            "indent-region columns 2..5 must be populated for row {row}"
        );
        let (Some(sym_word), Some(start_word), Some(end_word)) = (sym_word, start_word, end_word)
        else {
            continue;
        };
        let sym_val = CellsService.decode(CellKind::Symbol, sym_word);
        let start_val = CellsService.decode(CellKind::Number, start_word);
        let end_val = CellsService.decode(CellKind::Number, end_word);
        assert!(
            matches!(sym_val, Value::Symbol(_)),
            "expected Symbol in indent-region column 2"
        );
        assert!(
            matches!(start_val, Value::Number(_)),
            "expected Number in indent-region column 3"
        );
        assert!(
            matches!(end_val, Value::Number(_)),
            "expected Number in indent-region column 4"
        );
        if let (Value::Symbol(sym), Value::Number(start), Value::Number(end)) =
            (sym_val, start_val, end_val)
        {
            let text_bytes = words.text(TextId::from(u32::from(sym)));
            let text = std::str::from_utf8(<&[u8]>::from(text_bytes))
                .unwrap_or_default()
                .to_owned();
            out.push((text, i64::from(start), i64::from(end)));
        }
    }
}

/// Verifies Python's named relation `indent-region` against `tests/fixtures/relations/indent_region/input.py`.
fn check_indent_region_fixture(language: &ryo_language::LanguageConnection, relations_dir: &Path) {
    let walk = language.walk();
    let project = EmptyProject::default();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();

    let named_decls: &[FileRelation] = walk.named_declarations();
    assert_eq!(
        named_decls.len(),
        1_usize,
        "python must declare exactly one named relation (`indent-region`)"
    );
    let Some(indent_decl) = named_decls.first() else {
        return;
    };
    assert_eq!(
        indent_decl.name,
        name_ref_literal(b"indent-region"),
        "python's named relation must be `indent-region`"
    );
    let indent_bytes = std::fs::read(relations_dir.join("indent_region/input.py"));
    assert!(
        indent_bytes.is_ok(),
        "missing indent_region/input.py: {:?}",
        indent_bytes.err()
    );
    let Ok(indent_bytes) = indent_bytes else {
        return;
    };
    let walk_req = WalkRequest {
        path: SourcePath::from("indent_region/input.py"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(indent_bytes.as_slice()),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let request = VisitRequest {
        request: walk_req,
        needs: RelationNeeds(&[]),
        named: &[indent_decl],
        project: &project,
    };
    let mut indent_rows: Vec<(String, i64, i64)> = Vec::new();
    let visited = reader.visit(
        request,
        &mut tree,
        &mut symbols,
        &mut |file, visit_symbols| {
            let mut sink = ColumnSink::default();
            let mut sinks: [&mut dyn TableFill; 1] = [&mut sink];
            let req = NamedRequest {
                tree: file.tree,
                relations: &[indent_decl],
                request: walk_req,
                project: &project,
                words: file.named_words,
                symbols: visit_symbols,
            };
            let results = file.facts.named(req, &mut sinks);
            assert_eq!(results.len(), 1_usize, "expected one named relation result");
            assert!(
                matches!(results.first(), Some(Ok(FileRows::Complete))),
                "indent-region named fill must complete: {results:?}"
            );
            decode_indent_rows(&sink, file.named_words, &mut indent_rows);
        },
    );
    assert!(visited.is_ok(), "indent_region walk failed: {visited:?}");
    assert_eq!(
        indent_rows,
        vec![
            (String::new(), 0_i64, 15_i64),
            ("    ".to_owned(), 6_i64, 15_i64),
        ],
        "indent-region rows must match tests/fixtures/relations/indent_region/expected.rs"
    );
}

/// Probes every filesystem entry requested by `project_engine` under `workspace_dir`.
fn observe_workspace_entries(
    project_engine: &dyn ryo_language::ProjectEngine,
    request: &ProjectRequest,
    workspace_dir: &Path,
) -> ObservedEntries {
    let mut entries_requested = ProjectEntries::default();
    project_engine.project_entries(request, &mut entries_requested);
    let observed: Vec<EntryObservation> = entries_requested
        .0
        .iter()
        .map(|entry_path| {
            let full = workspace_dir.join(entry_path.as_ref());
            let state = match std::fs::metadata(&full) {
                Ok(meta) if meta.is_dir() => ObservedEntryState::Directory,
                Ok(meta) if meta.is_file() => ObservedEntryState::File,
                Ok(_) => ObservedEntryState::Other,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    ObservedEntryState::Missing
                }
                Err(_) => ObservedEntryState::Unknown,
            };
            EntryObservation {
                path: entry_path.clone(),
                state,
            }
        })
        .collect();
    ObservedEntries::new(observed)
}

/// Verifies `tests/fixtures/manifests/workspace` emits all 7 non-diagnostic project relations.
fn check_workspace_manifest_fixture(
    language: &ryo_language::LanguageConnection,
    fixtures: &Path,
    manifest_relations: &[Relation],
) {
    let project_engine = language.project();
    let walk = language.walk();
    let workspace_dir = fixtures.join("manifests/workspace");
    let mut raw_files = Vec::new();
    collect_files(&workspace_dir, &workspace_dir, &mut raw_files);
    let manifest_names: BTreeSet<&str> = project_engine
        .manifest_names()
        .iter()
        .map(|name| <&str>::from(*name))
        .collect();

    let mut files = Vec::new();
    let mut manifests = Vec::new();
    let mut notes = Vec::new();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let empty_project = EmptyProject::default();

    for (idx, (rel_path, bytes)) in raw_files.iter().enumerate() {
        files.push(FilePath::from(rel_path.clone()));
        let base = rel_path.rsplit('/').next().unwrap_or(rel_path.as_str());
        if manifest_names.contains(base)
            && let Ok(text) = std::str::from_utf8(bytes)
        {
            manifests.push(ManifestFile {
                path: FilePath::from(rel_path.clone()),
                text: ManifestText::from(text.to_owned()),
            });
        }
        let mut note = Bytes::default();
        if walk.recognizes(
            SourcePath::from(rel_path.as_str()),
            LanguageNaming::Detected,
        ) == Recognition::Reads
        {
            let req = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_path.as_str()),
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    source: ByteSlice::from(bytes.as_slice()),
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Wanted,
                    fields: FieldRequest::Unwanted,
                },
                needs: RelationNeeds(&[]),
                named: &[],
                project: &empty_project,
            };
            let visited = reader.visit(req, &mut tree, &mut symbols, &mut |file, _symbols| {
                note = file.notes.clone();
            });
            assert!(visited.is_ok(), "workspace file {rel_path} walk failed");
        }
        notes.push(note);
    }

    let mut base_request = ProjectRequest {
        root: RootPath::from(workspace_dir.to_string_lossy().into_owned()),
        repository: Repository::Disk,
        files,
        manifests,
        notes,
        wanted: manifest_relations.to_vec(),
        observed_entries: ObservedEntries::new(Vec::new()),
        given_inventory: GivenProjectInventory::default(),
        search_scope: ProjectSearchScope::default(),
    };
    base_request.observed_entries =
        observe_workspace_entries(project_engine, &base_request, &workspace_dir);

    let mut project_symbols = Symbols::default();
    let mut workspace_out = CountingRowWriter::default();
    let resolved = project_engine.project(&base_request, &mut project_symbols, &mut workspace_out);
    assert!(
        resolved.is_ok(),
        "workspace project resolve failed: {resolved:?}"
    );
    let emitted_workspace: BTreeSet<Relation> = workspace_out
        .counts
        .iter()
        .filter_map(|(&rel, &count)| (count > 0_usize).then_some(rel))
        .collect();
    for expected_rel in [
        Relation::AnalyzedSource,
        Relation::FilePackage,
        Relation::ModuleIdentity,
        Relation::PackageDependency,
        Relation::ProjectNamespaceMembership,
        Relation::SourceDependency,
        Relation::WorkspaceMember,
    ] {
        assert!(
            emitted_workspace.contains(&expected_rel),
            "workspace manifest fixture must emit {expected_rel:?}, emitted={emitted_workspace:?}"
        );
    }
}

/// Verifies `tests/fixtures/manifests/invalid-project` emits `ManifestDiagnostic` rows.
fn check_invalid_manifest_fixture(language: &ryo_language::LanguageConnection, fixtures: &Path) {
    let project_engine = language.project();
    let invalid_dir = fixtures.join("manifests/invalid-project");
    let invalid_text = std::fs::read_to_string(invalid_dir.join("pyproject.toml"));
    assert!(
        invalid_text.is_ok(),
        "missing invalid-project/pyproject.toml: {:?}",
        invalid_text.err()
    );
    let Ok(invalid_text) = invalid_text else {
        return;
    };
    let invalid_request = ProjectRequest {
        root: RootPath::from(invalid_dir.to_string_lossy().into_owned()),
        repository: Repository::Given,
        files: vec![FilePath::from("pyproject.toml".to_owned())],
        manifests: vec![ManifestFile {
            path: FilePath::from("pyproject.toml".to_owned()),
            text: ManifestText::from(invalid_text),
        }],
        notes: vec![Bytes::default()],
        wanted: vec![Relation::ManifestDiagnostic],
        observed_entries: ObservedEntries::new(Vec::new()),
        given_inventory: GivenProjectInventory::default(),
        search_scope: ProjectSearchScope::default(),
    };
    let mut invalid_symbols = Symbols::default();
    let mut invalid_out = CountingRowWriter::default();
    let invalid_resolved =
        project_engine.project(&invalid_request, &mut invalid_symbols, &mut invalid_out);
    assert!(
        invalid_resolved.is_ok(),
        "invalid-project resolve should emit diagnostics, not hard fail: {invalid_resolved:?}"
    );
    assert!(
        invalid_out
            .counts
            .get(&Relation::ManifestDiagnostic)
            .copied()
            .unwrap_or(0_usize)
            > 0_usize,
        "invalid-project fixture must emit ManifestDiagnostic rows"
    );
}

/// Verifies all 8 project/manifest relations against `tests/fixtures/manifests/{workspace,invalid-project}`.
fn check_manifest_fixtures(language: &ryo_language::LanguageConnection, fixtures: &Path) {
    let project_engine = language.project();
    let manifest_relations = [
        Relation::AnalyzedSource,
        Relation::FilePackage,
        Relation::ManifestDiagnostic,
        Relation::ModuleIdentity,
        Relation::PackageDependency,
        Relation::ProjectNamespaceMembership,
        Relation::SourceDependency,
        Relation::WorkspaceMember,
    ];
    for relation in manifest_relations {
        assert_eq!(
            project_engine.coverage(relation),
            Coverage::Answers,
            "project engine must answer {relation:?}"
        );
    }
    check_workspace_manifest_fixture(language, fixtures, &manifest_relations);
    check_invalid_manifest_fixture(language, fixtures);
}

/// Verifies public entrypoints (`linked`, `linked_with_settings`, `register`, `register_with_settings`)
/// and target version configuration identity.
fn check_public_api_and_settings() {
    let default_lang = ryo_python::linked(QuietKit);
    assert!(
        default_lang.is_ok(),
        "linked failed: {:?}",
        default_lang.err()
    );
    let Ok(default_lang) = default_lang else {
        return;
    };
    assert_eq!(
        default_lang.walk().uses_project(),
        ProjectUse::Reads,
        "python walk must read project context"
    );
    assert_eq!(
        <&str>::from(default_lang.walk().configuration_identity()),
        "python-target=latest",
        "default target identity must be python-target=latest"
    );

    let versions = [
        (PythonTargetVersion::Py37, "python-target=3.7"),
        (PythonTargetVersion::Py38, "python-target=3.8"),
        (PythonTargetVersion::Py39, "python-target=3.9"),
        (PythonTargetVersion::Py310, "python-target=3.10"),
        (PythonTargetVersion::Py311, "python-target=3.11"),
        (PythonTargetVersion::Py312, "python-target=3.12"),
        (PythonTargetVersion::Py313, "python-target=3.13"),
        (PythonTargetVersion::Py314, "python-target=3.14"),
        (PythonTargetVersion::Py315, "python-target=3.15"),
        (PythonTargetVersion::Latest, "python-target=latest"),
    ];
    for (version, expected_identity) in versions {
        let settings = PythonParserSettings::new(version);
        let configured = ryo_python::linked_with_settings(settings, QuietKit);
        assert!(
            configured.is_ok(),
            "linked_with_settings({version:?}) failed: {:?}",
            configured.err()
        );
        if let Ok(configured) = configured {
            assert_eq!(
                <&str>::from(configured.walk().configuration_identity()),
                expected_identity,
                "target version {version:?} must report {expected_identity}"
            );
        }
    }

    let mut registrar = CapturingRegistrar::default();
    let reg1 = ryo_python::register(QuietKit, &mut registrar);
    assert!(reg1.is_ok(), "register failed: {:?}", reg1.err());
    let reg2 = ryo_python::register_with_settings(
        PythonParserSettings::new(PythonTargetVersion::Py312),
        QuietKit,
        &mut registrar,
    );
    assert!(
        reg2.is_ok(),
        "register_with_settings failed: {:?}",
        reg2.err()
    );
    if let (Ok(reg1), Ok(reg2)) = (reg1, reg2) {
        assert!(
            reg1.contains("python"),
            "unexpected registered name: {reg1}"
        );
        assert!(
            reg2.contains("python"),
            "unexpected registered name: {reg2}"
        );
    }
    assert_eq!(
        registrar.names.len(),
        2_usize,
        "both registration calls must register with the registrar"
    );
}

/// Runs the conformance suite against `language` and `manifest_dir`.
pub(crate) fn conformance(language: &ryo_language::LanguageConnection, manifest_dir: &str) {
    let fixtures = Path::new(manifest_dir).join("tests/fixtures");
    let relations_dir = fixtures.join("relations");
    check_public_api_and_settings();
    check_catalog_relation_fixtures(language, &relations_dir);
    check_indent_region_fixture(language, &relations_dir);
    check_manifest_fixtures(language, &fixtures);
}
