//! Conformance contract verification for `ryo_python`:
//! - Every relation Python answers (`Coverage::Answers`, all 52 catalog relations) is decoded and
//!   compared cell-for-cell against `tests/fixtures/relations/<snake_case>/expected.rs`.
//! - Python's named relation `indent-region` is declared in `named_declarations()` and compared
//!   cell-for-cell against `tests/fixtures/relations/indent_region/expected.rs`.
//! - All 8 project/manifest relations (`AnalyzedSource`, `FilePackage`, `ManifestDiagnostic`,
//!   `ModuleIdentity`, `PackageDependency`, `ProjectNamespaceMembership`, `SourceDependency`,
//!   `WorkspaceMember`) are decoded and verified against `tests/fixtures/manifests/{workspace,invalid-project}`
//!   plus a two-root `ProjectNamespaceMembership` fixture preserving membership across roots.
//! - The factory accepts every `PythonTargetVersion` and ties `Latest` to Ruff's resolved version (`python-target=3.15`).
use super::contract::{TreeRelation, TreeView};
use super::relations::RelationFixture;
use super::tables_fake::Cell;
use super::tables_fake::ColumnSink;
use super::wiring;
use super::{contract, relations};
use crate::support::contract::FixtureLanguage;
use crate::support::observe::Observe as _;
use crate::support::tables_fake::{self, CheckFile};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::NameRef;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::RenderSupport;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;
use ryo_language::walk::concepts::parse_memory::types::BrokenManifestProbe;
use ryo_language::walk::concepts::parse_memory::types::HeapBytes;
use ryo_language::{Missing, ModuleIdentityRow, ReportText, RowsServicePort};
use ryo_provider_fixtures::Collect;
use ryo_python::settings::{PythonTargetVersion, Settings};
use ryo_replay::Capture;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Captures decoded manifest rows across all 8 project relations Python answers.
#[derive(Default)]
pub(super) struct CapturingManifestWriter {
    /// `AnalyzedSource` file IDs.
    pub(super) analyzed: Vec<FileId>,
    /// `FilePackage` `(path, package)` pairs.
    file_packages: Vec<(FileId, FileId)>,
    /// `ManifestDiagnostic` `(file, phase, message)` rows.
    diagnostics: Vec<(FileId, Symbol, Symbol)>,
    /// `ModuleIdentity` `(file, path, module, package, root)` rows.
    modules: Vec<(FileId, Symbol, Symbol, Symbol, Symbol)>,
    /// `PackageDependency` `(source, binding, package, requirement)` rows.
    package_deps: Vec<(FileId, Symbol, Symbol, Symbol)>,
    /// `ProjectNamespaceMembership` `(file, root, path, membership, kind)` rows.
    namespaces: Vec<(FileId, Symbol, Symbol, Symbol, Symbol)>,
    /// `SourceDependency` `(source, target, written)` rows.
    source_deps: Vec<(FileId, FileId, Symbol)>,
    /// `WorkspaceMember` `(workspace, package)` rows.
    workspace_members: Vec<(FileId, FileId)>,
}

/// Decode the manifest columns selected by the workspace oracles.
fn workspace_rows(mut rows: ProjectFileRows) -> Result<CapturingManifestWriter, String> {
    let mut recorded = ryo_provider_fixtures::collect(QuietKit);
    let _delivery = Delivery::from((&mut rows, &mut recorded));
    let cells = ryo_provider_fixtures::cells(QuietKit);
    let mut result = CapturingManifestWriter::default();
    for (&relation, records) in recorded.rows() {
        let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
        for row in records {
            assert_eq!(
                row.len(),
                kinds.len(),
                "workspace row width for {relation:?}"
            );
            let decoded: Vec<_> = row
                .iter()
                .zip(kinds)
                .map(|(word, kind)| cells.decode(*kind, CellWord::from(*word)))
                .collect();

            match (relation, decoded.as_slice()) {
                (Relation::AnalyzedSource, [Value::File(path)]) => result.analyzed.push(*path),
                (Relation::FilePackage, [Value::File(path), Value::File(package)]) => {
                    result.file_packages.push((*path, *package));
                }
                (
                    Relation::ManifestDiagnostic,
                    [
                        Value::File(file),
                        _,
                        _,
                        Value::Symbol(phase),
                        _,
                        _,
                        Value::Symbol(message),
                        ..,
                    ],
                ) => result.diagnostics.push((*file, *phase, *message)),
                (
                    Relation::ModuleIdentity,
                    [
                        Value::File(file),
                        Value::Symbol(path),
                        Value::Symbol(module),
                        Value::Symbol(package),
                        Value::Symbol(root),
                    ],
                ) => result
                    .modules
                    .push((*file, *path, *module, *package, *root)),
                (
                    Relation::PackageDependency,
                    [
                        Value::File(file),
                        _,
                        Value::Symbol(binding),
                        Value::Symbol(package),
                        _,
                        _,
                        _,
                        _,
                        Value::Symbol(spec),
                        ..,
                    ],
                ) => result.package_deps.push((*file, *binding, *package, *spec)),
                (
                    Relation::ProjectNamespaceMembership,
                    [
                        Value::File(file),
                        Value::Symbol(root),
                        Value::Symbol(path),
                        Value::Symbol(membership),
                        Value::Symbol(kind),
                    ],
                ) => result
                    .namespaces
                    .push((*file, *root, *path, *membership, *kind)),
                (
                    Relation::SourceDependency,
                    [
                        Value::File(source),
                        Value::File(target),
                        _,
                        Value::Symbol(written),
                    ],
                ) => {
                    result.source_deps.push((*source, *target, *written));
                }
                (Relation::WorkspaceMember, [Value::File(workspace), Value::File(package)]) => {
                    result.workspace_members.push((*workspace, *package));
                }
                _ => return Err(format!("unexpected row for {relation:?}: {decoded:?}")),
            }
        }
    }
    Ok(result)
}

/// Decodes a derived symbol from `symbols` into an owned `String`.
fn sym_text(symbols: &Symbols, sym: Symbol) -> String {
    match wiring::table(QuietKit).text_of(symbols, ByteSlice::from(&[][..]), sym) {
        SymbolText::Text(text) => <&str>::from(text).to_owned(),
        SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
    }
}

/// Looks up a file path string by `FileId`.
fn file_text(files: &[FilePath], id: FileId) -> String {
    let idx = usize::try_from(u32::from(id)).unwrap_or(usize::MAX);
    files
        .get(idx)
        .map_or_else(String::new, |path| path.as_ref().to_owned())
}

/// Silent `Instruments` kit for conformance tests.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Normalizes fixture filename `input.<stem>.<ext>` to `<stem>.<ext>` (matching `expected.rs`).
fn logical_fixture_path(folder_name: &str, file_name: &str) -> String {
    if let Some(rest) = file_name.strip_prefix("input.")
        && rest.contains('.')
    {
        format!("{folder_name}/{rest}")
    } else {
        format!("{folder_name}/{file_name}")
    }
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

/// Maps one catalog relation to its native `TreeRelation` projection when tree-backed.
fn tree_relation_of(relation: Relation) -> Option<TreeRelation> {
    if relation == Relation::SyntaxTree {
        Some(TreeRelation::SyntaxTree)
    } else if relation == Relation::SyntaxChild {
        Some(TreeRelation::SyntaxChild)
    } else if relation == Relation::SemanticSyntax {
        Some(TreeRelation::SemanticSyntax)
    } else if relation == Relation::SemanticChild {
        Some(TreeRelation::SemanticChild)
    } else {
        None
    }
}

/// Builds a full-column `Demand::Columns` for `relation`.
pub(super) fn all_columns_demand(relation: Relation) -> Demand {
    let col_kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
    let cols: Box<[ColumnNumber]> = (0..col_kinds.len())
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Walks all inputs for a single catalog relation fixture and checks decoded rows cell-for-cell.
fn check_one_catalog_relation(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    reader: &mut impl NumberedReader,

    symbols: &mut Symbols,
    relations_dir: &Path,
    item: RelationFixture,
) {
    let walk = language.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let relation = item.relation;
    let folder_name = item.expected.relation;
    let folder = relations_dir.join(folder_name);
    let inputs = inputs_in(&folder);
    assert!(
        !inputs.is_empty(),
        "answered relation {relation:?} is missing input.* fixture(s) in {}",
        folder.display()
    );
    let tree_rel = tree_relation_of(relation);
    let col_kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
    let demand = all_columns_demand(relation);
    let mut actual_raw: Vec<Vec<Cell>> = Vec::new();
    let mut actual_dfs: Vec<Vec<Cell>> = Vec::new();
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
        let shown = logical_fixture_path(folder_name, &file_name);
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown.as_str()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes.as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let visited = tables_fake::check_file(
            reader,
            request,
            symbols,
            CatalogRows {
                expected: item.expected.reading.answer.as_ref(),
                actual_dfs: &mut actual_dfs,
                actual_raw: &mut actual_raw,
                bytes: &bytes,
                shown: &shown,
                kinds: &vocabulary.kinds.0,
                unknowns,
                tree_rel,
                relation,
                demand: &demand,
                col_kinds,
            },
        );
        assert!(
            visited.is_ok(),
            "walk failed for {relation:?} ({shown}): {visited:?}"
        );
    }
    let mut expected_rows = item.expected.reading.rows;
    tables_fake::normalize_rows(relation, &mut expected_rows);
    let mut actual = if relation == Relation::AnnotationEvaluation {
        actual_raw
    } else {
        actual_dfs
    };
    tables_fake::normalize_rows(relation, &mut actual);
    assert_eq!(
        actual, expected_rows,
        "conformance mismatch for {relation:?} ({folder_name})"
    );
}

/// Verifies every catalog relation Python answers cell-for-cell against its `expected.rs`.
fn check_catalog_relation_fixtures(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    relations_dir: &Path,
) {
    let walk = language.as_ref().walk.as_ref();
    let all = ryo_provider_fixtures::catalog(QuietKit).all();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

    let fixtures = relations::catalog_fixtures();
    let answered_set: BTreeSet<Relation> = all
        .iter()
        .copied()
        .filter(|&rel| walk.coverage(rel) == Coverage::Answers)
        .collect();
    let fixture_set: BTreeSet<Relation> = fixtures.iter().map(|item| item.relation).collect();
    assert_eq!(
        answered_set, fixture_set,
        "catalog_fixtures() must match the exact 52 relations Python answers"
    );
    assert_eq!(
        fixtures.len(),
        52_usize,
        "expected 52 answered catalog relations (48 filled + 4 tree-backed), got {}",
        fixtures.len()
    );

    for item in fixtures {
        check_one_catalog_relation(language, &mut reader, &mut symbols, relations_dir, item);
    }
}

/// Verifies Python's named relation `indent-region` cell-for-cell against `indent_region/expected.rs`.
fn check_indent_region_fixture(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    relations_dir: &Path,
) {
    let shown = "indent_region/input.py";
    let actual_rows = std::fs::read(relations_dir.join(shown))
        .map_err(|error| error.to_string())
        .and_then(|bytes| read_indent_region_fixture(language, shown, &bytes));
    let expected = relations::indent_region_expected();
    assert_eq!(
        actual_rows,
        Ok(expected.rows),
        "indent-region rows must match tests/fixtures/relations/indent_region/expected.rs cell-for-cell"
    );
}

/// Decodes the production named relation with the same column and DFS mapping as conformance.
pub(super) fn read_indent_region_fixture(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    shown: &str,
    indent_bytes: &[u8],
) -> Result<Vec<Vec<Cell>>, String> {
    let walk = language.as_ref().walk.as_ref();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

    let named_decls: &[FileRelation] = walk.named_declarations();
    assert_eq!(
        named_decls.len(),
        1_usize,
        "python must declare exactly one named relation (`indent-region`)"
    );
    let indent_decl = named_decls
        .first()
        .ok_or_else(|| "missing indent-region declaration".to_owned())?;
    assert_eq!(
        indent_decl.name,
        NameRef::literal("indent-region"),
        "python's named relation must be `indent-region`"
    );
    let col_kinds: Vec<CellKind> = indent_decl.columns.iter().map(|col| col.kind).collect();
    let walk_req = WalkRequest {
        path: SourcePath::from(shown),
        file: FileId::from(0_u32),
        source: ByteSlice::from(indent_bytes),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let request = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut actual_rows: Vec<Vec<Cell>> = Vec::new();
    let visited = tables_fake::check_file(
        &mut reader,
        request,
        &mut symbols,
        IndentRows {
            actual_rows: &mut actual_rows,
            indent_decl,
            col_kinds,
            indent_bytes,
            shown,
            unknowns,
        },
    );
    visited.map_err(|error| format!("indent_region walk failed: {error:?}"))?;
    actual_rows.sort();
    Ok(actual_rows)
}

/// Probes every filesystem entry requested by `project_engine` under `workspace_dir`.
fn observe_workspace_entries(
    project_engine: &impl LinkedServicePort,
    request: &ProjectRequest<'_>,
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
                Err(err) if err.kind() == ErrorKind::NotFound => ObservedEntryState::Missing,
                Err(_) => ObservedEntryState::Unknown,
            };
            EntryObservation {
                path: entry_path.clone(),
                state,
            }
        })
        .collect();
    ObservedEntries::from(observed)
}

/// Verifies decoded workspace package and module-identity rows.
fn assert_workspace_package_and_module_rows(
    files: &[FilePath],
    project_symbols: &Symbols,
    out: &CapturingManifestWriter,
) {
    let mut analyzed: Vec<String> = out
        .analyzed
        .iter()
        .map(|&id| file_text(files, id))
        .collect();
    analyzed.sort();
    assert_eq!(
        analyzed,
        vec![
            "app.py".to_owned(),
            "packages/lib_one/src/lib_one/__init__.py".to_owned(),
            "packages/lib_one/src/lib_one/workers.py".to_owned(),
        ],
        "AnalyzedSource rows mismatch"
    );

    let mut workspace_members: Vec<(String, String)> = out
        .workspace_members
        .iter()
        .map(|&(ws, pkg)| (file_text(files, ws), file_text(files, pkg)))
        .collect();
    workspace_members.sort();
    assert_eq!(
        workspace_members,
        vec![
            (
                "pyproject.toml".to_owned(),
                "packages/lib.two/pyproject.toml".to_owned()
            ),
            (
                "pyproject.toml".to_owned(),
                "packages/lib_one/pyproject.toml".to_owned()
            ),
        ],
        "WorkspaceMember rows mismatch"
    );

    let mut file_packages: Vec<(String, String)> = out
        .file_packages
        .iter()
        .map(|&(src, pkg)| (file_text(files, src), file_text(files, pkg)))
        .collect();
    file_packages.sort();
    assert!(
        file_packages.contains(&("app.py".to_owned(), "pyproject.toml".to_owned()))
            && file_packages.contains(&(
                "packages/lib_one/src/lib_one/workers.py".to_owned(),
                "packages/lib_one/pyproject.toml".to_owned()
            )),
        "FilePackage rows missing expected mappings: {file_packages:?}"
    );

    let mut modules: Vec<(String, String, String, String, String)> = out
        .modules
        .iter()
        .map(|&(file, path, module, pkg, root)| {
            (
                file_text(files, file),
                sym_text(project_symbols, path),
                sym_text(project_symbols, module),
                sym_text(project_symbols, pkg),
                sym_text(project_symbols, root),
            )
        })
        .collect();
    modules.sort();
    assert_eq!(
        modules,
        vec![
            (
                "packages/lib_one/src/lib_one/__init__.py".to_owned(),
                "lib_one.__init__".to_owned(),
                "__init__".to_owned(),
                "lib_one".to_owned(),
                "lib_one".to_owned(),
            ),
            (
                "packages/lib_one/src/lib_one/workers.py".to_owned(),
                "lib_one.workers".to_owned(),
                "workers".to_owned(),
                "lib_one".to_owned(),
                "lib_one".to_owned(),
            ),
        ],
        "ModuleIdentity rows mismatch"
    );
}

/// Verifies decoded workspace dependency and two-root namespace membership rows.
fn assert_workspace_dependency_and_namespace_rows(
    files: &[FilePath],
    project_symbols: &Symbols,
    out: &CapturingManifestWriter,
) {
    let pkg_deps: Vec<(String, String, String)> = out
        .package_deps
        .iter()
        .map(|&(src, _, pkg, req)| {
            (
                file_text(files, src),
                sym_text(project_symbols, pkg),
                sym_text(project_symbols, req),
            )
        })
        .collect();
    assert!(
        !pkg_deps.is_empty(),
        "PackageDependency must emit decoded rows"
    );

    let mut source_deps: Vec<(String, String, String)> = out
        .source_deps
        .iter()
        .map(|&(src, tgt, written)| {
            (
                file_text(files, src),
                file_text(files, tgt),
                sym_text(project_symbols, written),
            )
        })
        .collect();
    source_deps.sort();
    assert_eq!(
        source_deps,
        vec![
            (
                "app.py".to_owned(),
                "packages/lib_one/src/lib_one/__init__.py".to_owned(),
                "lib_one".to_owned(),
            ),
            (
                "app.py".to_owned(),
                "packages/lib_one/src/lib_one/workers.py".to_owned(),
                "workers".to_owned(),
            ),
            (
                "packages/lib_one/src/lib_one/__init__.py".to_owned(),
                "packages/lib_one/src/lib_one/workers.py".to_owned(),
                "workers".to_owned(),
            ),
        ],
        "SourceDependency rows mismatch"
    );

    let mut namespaces: Vec<(String, String, String, String, String)> = out
        .namespaces
        .iter()
        .map(|&(file, root, path, membership, kind)| {
            (
                file_text(files, file),
                sym_text(project_symbols, root),
                sym_text(project_symbols, path),
                sym_text(project_symbols, membership),
                sym_text(project_symbols, kind),
            )
        })
        .collect();
    namespaces.sort();
    assert!(
        namespaces.contains(&(
            "app.py".to_owned(),
            "lib_one".to_owned(),
            "lib_one".to_owned(),
            "present".to_owned(),
            "package".to_owned(),
        )),
        "two-root ProjectNamespaceMembership must preserve lib_one Package across roots: {namespaces:?}"
    );
    assert!(
        namespaces.contains(&(
            "app.py".to_owned(),
            "lib_one".to_owned(),
            "lib_one.workers".to_owned(),
            "present".to_owned(),
            "module".to_owned(),
        )),
        "two-root ProjectNamespaceMembership must preserve lib_one.workers Module across roots: {namespaces:?}"
    );
}

/// The same sorted fixture inventory and notes feed conformance and every item replay.
pub(super) struct LoadedManifestCase {
    /// Paths in file identifier order.
    files: Vec<FilePath>,
    /// Manifest texts supplied to project resolution.
    manifests: Vec<ManifestFile>,
    /// Notes prepared by walking the captured sources.
    notes: Vec<Bytes>,
}

/// Prepare project inputs and notes in the same order as the fixture files.
fn load_manifest_case(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    raw_files: &[(String, Vec<u8>)],
) -> LoadedManifestCase {
    let project_engine = language.as_ref().project.as_ref();
    let walk = language.as_ref().walk.as_ref();
    let manifest_names: BTreeSet<&str> = project_engine
        .manifest_names()
        .iter()
        .map(|name| <&str>::from(*name))
        .collect();

    let mut files = Vec::new();
    let mut manifests = Vec::new();
    let mut notes = Vec::new();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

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
        if walk.recognizes(SourcePath::from(rel_path.as_str())) == Recognition::Reads {
            let req = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_path.as_str()),
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    source: ByteSlice::from(bytes.as_slice()),
                    fields: FieldRequest::Unwanted,
                    fills: FillDemand::Unwanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            };
            let visited = reader.visit(req, &mut symbols, &mut |file, _symbols| {
                note = file.notes.clone();
            });
            assert!(visited.is_ok(), "workspace file {rel_path} walk failed");
        }
        notes.push(note);
    }

    LoadedManifestCase {
        files,
        manifests,
        notes,
    }
}

/// Load and check every project input before the selected operation.
pub(super) fn load_replay_manifest(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    capture: &Capture,
    folder: &str,
) -> Result<LoadedManifestCase, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(folder);
    let mut raw = Vec::new();
    collect_files(&root, &root, &mut raw);
    for (path, bytes) in &mut raw {
        *path =
            ryo_replay::rows::manifest_input(Some((capture, folder)), std::mem::take(path), bytes)?;
    }
    Ok(load_manifest_case(language, &raw))
}

/// The import roots in the workspace fixture.
fn workspace_scope() -> ProjectSearchScope {
    ProjectSearchScope::Declared(vec![
        FilePath::from(String::new()),
        FilePath::from("packages/lib_one/src".to_owned()),
    ])
}

/// Verifies `tests/fixtures/manifests/workspace` emits exact decoded rows for all 7 non-diagnostic
/// project relations.
fn check_workspace_manifest_fixture(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures: &Path,
    manifest_relations: &[Relation],
) {
    let project_engine = language.as_ref().project.as_ref();
    let workspace_dir = fixtures.join("manifests/workspace");
    let mut raw = Vec::new();
    collect_files(&workspace_dir, &workspace_dir, &mut raw);
    let LoadedManifestCase {
        files,
        manifests,
        notes,
    } = load_manifest_case(language, &raw);
    let root_path = RootPath::from(workspace_dir.to_string_lossy().into_owned());
    let empty_observed = ObservedEntries::default();
    let given_inventory = GivenProjectInventory::default();
    let search_scope = workspace_scope();
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
    let mut base_request = ProjectRequest {
        root: &root_path,
        repository: Repository::Disk,
        files: &files,
        manifests: &manifests,
        notes: &note_slices,
        wanted: manifest_relations,
        observed_entries: &empty_observed,
        given_inventory: &given_inventory,
        search_scope: &search_scope,
    };
    let observed = observe_workspace_entries(project_engine, &base_request, &workspace_dir);
    base_request.observed_entries = &observed;

    let mut project_symbols = Symbols::default();
    let mut rows = ProjectFileRows::default();
    let resolved = project_engine.project(&base_request, &mut project_symbols, &mut rows);
    assert!(
        resolved.is_ok(),
        "workspace project resolve failed: {resolved:?}"
    );
    let decoded = workspace_rows(rows);
    assert!(
        decoded.is_ok(),
        "workspace row mismatch: {:?}",
        decoded.as_ref().err()
    );
    let Ok(out) = decoded else {
        return;
    };
    assert_workspace_package_and_module_rows(&files, &project_symbols, &out);
    assert_workspace_dependency_and_namespace_rows(&files, &project_symbols, &out);
}

/// Verifies `tests/fixtures/manifests/invalid-project` emits exact decoded `ManifestDiagnostic` rows.
fn check_invalid_manifest_fixture(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures: &Path,
) {
    let project_engine = language.as_ref().project.as_ref();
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
    let files = vec![FilePath::from("pyproject.toml".to_owned())];
    let root_path = RootPath::from(invalid_dir.to_string_lossy().into_owned());
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(invalid_text),
    }];
    let note_slices = [ByteSlice::from(&b""[..])];
    let wanted = [Relation::ManifestDiagnostic];
    let observed_entries = ObservedEntries::default();
    let given_inventory = GivenProjectInventory {
        entries: Vec::new(),
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let search_scope = ProjectSearchScope::default();
    let invalid_request = ProjectRequest {
        root: &root_path,
        repository: Repository::Given,
        files: &files,
        manifests: &manifests,
        notes: &note_slices,
        wanted: &wanted,
        observed_entries: &observed_entries,
        given_inventory: &given_inventory,
        search_scope: &search_scope,
    };
    let mut invalid_symbols = Symbols::default();
    let mut rows = ProjectFileRows::default();
    let invalid_resolved =
        project_engine.project(&invalid_request, &mut invalid_symbols, &mut rows);
    assert!(
        invalid_resolved.is_ok(),
        "invalid-project resolve should emit diagnostics, not hard fail: {invalid_resolved:?}"
    );
    let decoded = workspace_rows(rows);
    assert!(
        decoded.is_ok(),
        "workspace row mismatch: {:?}",
        decoded.as_ref().err()
    );
    let Ok(invalid_out) = decoded else {
        return;
    };
    let diags: Vec<(String, String, String)> = invalid_out
        .diagnostics
        .iter()
        .map(|&(file, phase, msg)| {
            (
                file_text(&files, file),
                sym_text(&invalid_symbols, phase),
                sym_text(&invalid_symbols, msg),
            )
        })
        .collect();
    assert!(
        diags
            .iter()
            .any(|(file, phase, msg)| file == "pyproject.toml"
                && !phase.is_empty()
                && !msg.is_empty()),
        "invalid-project fixture must emit decoded ManifestDiagnostic rows with file, phase, and message: {diags:?}"
    );
}

/// Verifies all 8 project/manifest relations against `tests/fixtures/manifests/{workspace,invalid-project}`.
fn check_manifest_fixtures(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures: &Path,
) {
    let project_engine = language.as_ref().project.as_ref();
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

/// Checks registration and the configuration identity of each target version.
fn check_public_api_and_settings() {
    let default_lang = FixtureLanguage::linked(QuietKit);
    assert!(
        default_lang.is_ok(),
        "linked failed: {:?}",
        default_lang.err()
    );
    let Ok(default_lang) = default_lang else {
        return;
    };
    assert_eq!(
        default_lang.as_ref().walk.as_ref().uses_project(),
        ProjectUse::Reads,
        "python walk must read project context"
    );
    assert_eq!(
        <&str>::from(default_lang.as_ref().walk.as_ref().configuration_identity()),
        "python-target=3.15",
        "default target identity must tie Latest to python-target=3.15"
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
        (PythonTargetVersion::Latest, "python-target=3.15"),
    ];
    for (version, expected_identity) in versions {
        let settings = Settings::new(version);
        let configured = contract::configured_provider(QuietKit, settings);
        assert!(
            configured.is_ok(),
            "factory failed for {version:?}: {:?}",
            configured.err()
        );
        if let Ok(configured) = configured {
            assert_eq!(
                configured.as_ref().identity.name.as_ref(),
                "python",
                "registered name for {version:?}"
            );
            assert_eq!(
                <&str>::from(configured.as_ref().walk.as_ref().configuration_identity()),
                expected_identity,
                "target version {version:?} must report {expected_identity}"
            );
        }
    }
}

/// Runs the conformance suite against `language` and `manifest_dir`.
pub(crate) fn conformance(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    manifest_dir: &str,
) {
    manifest_reports_keep_scope_and_delivery_order();
    let fixtures = Path::new(manifest_dir).join("tests/fixtures");
    let relations_dir = fixtures.join("relations");
    check_public_api_and_settings();
    check_catalog_relation_fixtures(language, &relations_dir);
    check_indent_region_fixture(language, &relations_dir);
    check_manifest_fixtures(language, &fixtures);
    let wanted_gate =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, language, |_| {
            HeapBytes::from(0_usize)
        })
        .check_project_wanted_gate(
            BrokenManifestProbe::Broken {
                path: SourcePath::from("pyproject.toml"),
                text: ByteSlice::from(b"[project\nbroken".as_slice()),
            },
            PerFileSupport::Supported,
        );
    assert!(
        wanted_gate.is_ok(),
        "python project wanted-gate contract failed: {wanted_gate:?}"
    );
    let render_cap =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, language, |_| {
            HeapBytes::from(0_usize)
        })
        .check_render_capability(
            SourcePath::from("probe.py"),
            ByteSlice::from(b"x = 1\n".as_slice()),
            RenderSupport::Supported,
        );
    assert!(
        render_cap.is_ok(),
        "python render capability contract failed: {render_cap:?}"
    );
}

/// Preserve emission order even if a global cause begins with the file marker.
fn manifest_reports_keep_scope_and_delivery_order() {
    let mut output = ryo_provider_fixtures::collect(QuietKit);
    let file = FileId::from(4_u32);
    RowsServicePort::<ModuleIdentityRow>::partial_at(
        &mut output,
        file,
        ReportText::from("first"),
        Missing::Any,
    );
    RowsServicePort::<ModuleIdentityRow>::partial(
        &mut output,
        ReportText::from("file=2 second"),
        Missing::Any,
    );
    RowsServicePort::<ModuleIdentityRow>::partial_at(
        &mut output,
        file,
        ReportText::from("third"),
        Missing::Any,
    );
    assert_eq!(
        manifest_partials(&output, Relation::ModuleIdentity),
        Ok(vec![
            format!("{file:?} first Any"),
            "file=2 second Any".to_owned(),
            format!("{file:?} third Any")
        ]),
        "replay must preserve interleaved report order and scope"
    );
    assert_eq!(
        manifest_partials(&output, Relation::FilePackage),
        Err("unexpected partial outside FilePackage".to_owned()),
        "replay must reject reports from unrelated relations"
    );
}

/// Reconstruct the original sequence of global and file-specific reports.
/// The collector preserves ordering in its scoped display strings and stores
/// the raw payloads in separate lists for each scope.
fn manifest_partials<C>(out: &Collect<C>, relation: Relation) -> Result<Vec<String>, String>
where
    C: CellsServicePort,
{
    if out.partials().keys().any(|seen| *seen != relation) {
        return Err(format!("unexpected partial outside {relation:?}"));
    }
    if out.partials().get(&relation).map_or(0, Vec::len)
        != out.raw_partials().len() + out.raw_partials_at().len()
    {
        return Err(format!("incomplete partial sequence for {relation:?}"));
    }
    // The collector escapes file-like global causes with a reserved cause prefix.
    let mut unscoped = out.raw_partials().iter();
    let mut scoped = out.raw_partials_at().iter();
    out.partials()
        .get(&relation)
        .into_iter()
        .flatten()
        .map(|report| {
            if report.starts_with("file=") {
                scoped
                    .next()
                    .map(|(_, file, cause, missing)| format!("{file:?} {cause} {missing:?}"))
            } else {
                unscoped
                    .next()
                    .map(|(_, cause, missing)| format!("{cause} {missing:?}"))
            }
            .ok_or_else(|| format!("missing raw payload for {report}"))
        })
        .collect()
}

/// Select the decoder once for every row of the requested relation.
fn manifest_decoder(
    kit: impl Instruments,
    relation: Relation,
) -> impl Fn(&[u64], &[FilePath], &Symbols) -> String {
    let kinds = ryo_provider_fixtures::catalog(kit.clone()).kinds(relation);
    let decoder = ryo_provider_fixtures::cells(kit.clone());
    let table = wiring::table(kit);
    move |row, files, symbols| {
        assert_eq!(kinds.len(), row.len(), "catalog width for {relation:?}");
        let mut cells = Vec::new();
        for (kind, word) in kinds.iter().zip(row) {
            let value = match decoder.decode(*kind, CellWord::from(*word)) {
                Value::File(file) => format!("File({:?})", file_text(files, file)),
                Value::Symbol(symbol) => {
                    let name = match table.text_of(symbols, ByteSlice::from(&[][..]), symbol) {
                        SymbolText::Text(text) => <&str>::from(text),
                        SymbolText::NoBytes | SymbolText::NotUtf8 => "",
                    };
                    format!("Name({name:?})")
                }
                other @ (Value::Node(_)
                | Value::Name(_)
                | Value::Span(_)
                | Value::Number(_)
                | Value::Flag(_)) => format!("{other:?}"),
            };
            cells.push(value);
        }
        format!("[{}]", cells.join(", "))
    }
}

/// Run one requested relation through the public project port and decode every emitted cell.
pub(super) fn replay_manifest(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    loaded: &LoadedManifestCase,
    folder: &str,
    relation: Relation,
    kit: impl Instruments,
) -> Result<String, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(folder);
    let workspace = folder == "workspace";
    let scope = if workspace {
        workspace_scope()
    } else {
        ProjectSearchScope::default()
    };
    let notes: Vec<ByteSlice<'_>> = loaded.notes.iter().map(ByteSlice::from).collect();
    let inventory = GivenProjectInventory {
        entries: Vec::new(),
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let mut request = ProjectRequest {
        root: &RootPath::from(root.to_string_lossy().into_owned()),
        repository: if workspace {
            Repository::Disk
        } else {
            Repository::Given
        },
        files: &loaded.files,
        manifests: &loaded.manifests,
        notes: &notes,
        wanted: &[relation],
        observed_entries: &ObservedEntries::default(),
        given_inventory: &inventory,
        search_scope: &scope,
    };
    let observed = if workspace {
        observe_workspace_entries(language.as_ref().project.as_ref(), &request, &root)
    } else {
        ObservedEntries::default()
    };
    request.observed_entries = &observed;
    let mut symbols = Symbols::default();
    let mut rows = ProjectFileRows::default();
    let resolved = language
        .as_ref()
        .project
        .as_ref()
        .project(&request, &mut symbols, &mut rows)
        .map_err(|error| error.to_string())?;
    let decode = manifest_decoder(kit.clone(), relation);
    let mut out = ryo_provider_fixtures::collect(kit);
    let _delivery = Delivery::from((&mut rows, &mut out));
    let partials = manifest_partials(&out, relation)?;
    if relation == Relation::PackageDependency && !resolved.refused.is_empty() {
        if !out.rows().is_empty() {
            return Err("unexpected rows accompanying a refused package".to_owned());
        }
        let reasons: Vec<_> = resolved
            .refused
            .iter()
            .map(|error| (error.path.as_ref(), error.reason.as_ref()))
            .collect();
        return Ok(format!("refused {reasons:?}\npartials {partials:?}\n"));
    }
    if out.rows().len() != 1 {
        return Err(format!("expected only the requested {relation:?} relation"));
    }
    let recorded = out
        .rows()
        .get(&relation)
        .ok_or_else(|| format!("no rows for {relation:?}"))?;
    let mut answer: Vec<_> = recorded
        .iter()
        .map(|row| decode(row, &loaded.files, &symbols))
        .collect();
    answer.sort();
    Ok(format!("{}\npartials {:?}\n", answer.join("\n"), partials))
}

/// Verify the selected relation output while the provider lends this file.
struct IndentRows<'a> {
    /// Observed actual rows.
    actual_rows: &'a mut Vec<Vec<Cell>>,
    /// Observed indent decl.
    indent_decl: &'a FileRelation,
    /// Observed col kinds.
    col_kinds: Vec<CellKind>,
    /// Observed indent bytes.
    indent_bytes: &'a [u8],
    /// Logical path of this sample.
    shown: &'a str,
    /// Unknown names from the worker vocabulary.
    unknowns: &'a [UnknownName],
}
impl CheckFile for IndentRows<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _visit_symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            actual_rows,
            indent_decl,
            col_kinds,
            indent_bytes,
            shown,
            unknowns,
        } = self;
        let dfs_map = tables_fake::dfs_order_map(file.tree);
        let mut sink = ColumnSink::default();
        let mut sinks: [&mut ColumnSink; 1] = [&mut sink];
        let req = NamedRequest {
            relations: &[indent_decl],
            words: file.named_words,
        };
        let results = tables_fake::named(facts, req, &mut sinks);
        assert_eq!(results.len(), 1_usize, "expected one named relation result");
        assert!(
            matches!(results.first(), Some(Ok(FileRows::Complete))),
            "indent-region named fill must complete: {results:?}"
        );
        let lookup = &*file.named_words;
        let decoded = tables_fake::reading(
            &sink.columns,
            &col_kinds,
            lookup,
            indent_bytes,
            shown,
            unknowns,
        );
        *actual_rows = tables_fake::remap_nodes(decoded, &dfs_map);
    }
}

/// Verify the selected relation output while the provider lends this file.
struct CatalogRows<'a> {
    /// Full demand result promised by the typed fixture.
    expected: Option<&'a FactAnswer>,
    /// Observed actual dfs.
    actual_dfs: &'a mut Vec<Vec<Cell>>,
    /// Observed actual raw.
    actual_raw: &'a mut Vec<Vec<Cell>>,
    /// Input bytes for this visit.
    bytes: &'a [u8],
    /// Logical path of this sample.
    shown: &'a str,
    /// Observed kinds.
    kinds: &'a [NameText<'static>],
    /// Unknown names from the worker vocabulary.
    unknowns: &'a [UnknownName],
    /// Observed tree rel.
    tree_rel: Option<TreeRelation>,
    /// Relation selected by this case.
    relation: Relation,
    /// Selected relation columns.
    demand: &'a Demand,
    /// Observed col kinds.
    col_kinds: &'a [CellKind],
}
impl CheckFile for CatalogRows<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            expected,
            actual_dfs,
            actual_raw,
            bytes,
            shown,
            kinds,
            unknowns,
            tree_rel,
            relation,
            demand,
            col_kinds,
        } = self;
        let dfs_map = tables_fake::dfs_order_map(file.tree);
        if let Some(native) = tree_rel {
            assert_eq!(expected, None, "native projections have no fill extent");
            let view = TreeView {
                tree: file.tree,
                words: file.words,
                symbols,
                kinds,
                fields: &file.fields.0,
                source: bytes,
                shown,
                dfs_map: &dfs_map,
            };
            actual_dfs.extend(contract::project_tree_relation(native, &view));
            return;
        }
        let mut sink = ColumnSink::default();
        let answer = tables_fake::fill(facts, relation, demand, file.fact_words, &mut sink);
        assert!(
            Some(&answer) == expected,
            "answered relation {relation:?} did not answer fixture {shown}: {answer:?}"
        );
        assert_eq!(sink.puts, sink.columns.len(), "every put column stored");
        let lookup = &*file.fact_words;
        let decoded =
            tables_fake::reading(&sink.columns, col_kinds, lookup, bytes, shown, unknowns);
        actual_raw.extend(decoded.clone());
        actual_dfs.extend(tables_fake::remap_nodes(decoded, &dfs_map));
    }
}
