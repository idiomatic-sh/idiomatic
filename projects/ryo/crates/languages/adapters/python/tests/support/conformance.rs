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

use super::contract::{
    Cell, TreeRelation, TreeView, decode_columns, dfs_order_map, project_tree_relation, remap_nodes,
};
use super::relations::{catalog_fixtures, indent_region_expected};
use super::table_fill::ColumnSink;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    AnalyzedSourceRow, ByteSlice, Bytes, Catalog as _, CatalogService, CellKind, ColumnNumber,
    ColumnSet, Coverage, Demand, EntryObservation, FactAnswer, FieldRequest, FileId,
    FilePackageRow, FilePath, FileRelation, FileRows, FileTree, GivenProjectInventory, Instruments,
    LanguageNaming, LanguageRegistration, ManifestDiagnosticRow, ManifestFile, ManifestText,
    MeasurementCount, Missing, ModuleIdentityRow, NamedRequest, NoteRequest, NumberedWalk,
    ObservedEntries, ObservedEntryState, OutcomeName, PackageDependencyRow, PointName,
    ProjectEntries, ProjectInventoryCompleteness, ProjectNamespaceMembershipRow, ProjectRequest,
    ProjectSearchScope, ProjectUse, Recognition, Relation, ReportText, Repository, RootPath, Rows,
    SourceDependencyRow, SourcePath, Symbol, SymbolTable as _, SymbolTableService, SymbolText,
    Symbols, TableFill, VisitRequest, WalkFactoryServicePort, WalkRequest, WordRequest,
    WorkspaceMemberRow, name_ref_literal,
};
use ryo_python::settings::{PythonTargetVersion, Settings};
use std::collections::{BTreeMap, BTreeSet};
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

/// Implements no-op `Rows<Row>` for non-manifest relations on `CapturingManifestWriter`.
macro_rules! impl_unused_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( impl_unused_rows!(@group $group { $( $variant $row ; )* }); )*
    };
    (@group manifest { $( $variant:ident $row:ident ; )* }) => {};
    (@group $other:ident { $( $variant:ident $row:ident ; )* }) => {
        $(
            impl Rows<ryo_language::$row> for CapturingManifestWriter {
                fn write(&mut self, _row: ryo_language::$row) {}
                fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
                fn partial_at(
                    &mut self,
                    _file: FileId,
                    _report: ReportText<'_>,
                    _missing: Missing,
                ) {
                }
            }
        )*
    };
}

ryo_language::each_relation!(impl_unused_rows);

impl Rows<AnalyzedSourceRow> for CapturingManifestWriter {
    fn write(&mut self, row: AnalyzedSourceRow) {
        self.analyzed.push(row.path);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<FilePackageRow> for CapturingManifestWriter {
    fn write(&mut self, row: FilePackageRow) {
        self.file_packages.push((row.path, row.package));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<ManifestDiagnosticRow> for CapturingManifestWriter {
    fn write(&mut self, row: ManifestDiagnosticRow) {
        self.diagnostics.push((row.file, row.phase, row.message));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<ModuleIdentityRow> for CapturingManifestWriter {
    fn write(&mut self, row: ModuleIdentityRow) {
        self.modules.push((
            row.file,
            row.path,
            row.module_name,
            row.package_name,
            row.package_root_name,
        ));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<PackageDependencyRow> for CapturingManifestWriter {
    fn write(&mut self, row: PackageDependencyRow) {
        self.package_deps
            .push((row.source, row.binding, row.package, row.requirement));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<ProjectNamespaceMembershipRow> for CapturingManifestWriter {
    fn write(&mut self, row: ProjectNamespaceMembershipRow) {
        self.namespaces
            .push((row.file, row.root, row.path, row.membership, row.kind));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<SourceDependencyRow> for CapturingManifestWriter {
    fn write(&mut self, row: SourceDependencyRow) {
        self.source_deps.push((row.source, row.target, row.written));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

impl Rows<WorkspaceMemberRow> for CapturingManifestWriter {
    fn write(&mut self, row: WorkspaceMemberRow) {
        self.workspace_members.push((row.workspace, row.package));
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

/// Decodes a derived symbol from `symbols` into an owned `String`.
fn sym_text(symbols: &Symbols, sym: Symbol) -> String {
    match SymbolTableService.text_of(symbols, ByteSlice::from(&[][..]), sym) {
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

/// Minimal `LanguageRegistration` capturing the registered language name.
#[derive(Default)]
struct CapturingRegistrar {
    /// Registered names in call order.
    names: Vec<String>,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P> = (
    &'a mut CapturingRegistrar,
    ryo_language::LanguageName,
    ryo_language::LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P>(RegistrationInputs<'a, W, P>);

impl<'a, W, P> From<RegistrationInputs<'a, W, P>> for PendingRegistration<'a, W, P> {
    fn from(inputs: RegistrationInputs<'a, W, P>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments> LanguageRegistration<I> for CapturingRegistrar {
    type Table = SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        SymbolTableService
    }
    type Registered = String;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, SymbolTableService>, P>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ryo_language::connection::concepts::manifest::interface::ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, SymbolTableService>, P>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_language::Dictionaries<Instruments = I>,
    P: ryo_language::connection::concepts::manifest::interface::ProjectEngine + 'static,
{
    type Registered = String;

    fn register(self) -> Self::Registered {
        let (registrar, name, _build, _walk, _project) = self.0;
        let label = format!("{name:?}");
        registrar.names.push(label.clone());
        label
    }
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

/// Canonicalizes an equivalence-class representative column (`ExpressionShape` / `ConstantKey`) so
/// each equivalence class is represented by the minimum `Cell::Node` id in that class.
fn canonicalize_representative_column(rows: &mut [Vec<Cell>], rep_col: usize) {
    let mut min_for_rep: BTreeMap<u32, u32> = BTreeMap::new();
    for row in rows.iter() {
        if let (Some(Cell::Node(id)), Some(Cell::Node(rep))) = (row.first(), row.get(rep_col)) {
            let entry = min_for_rep.entry(*rep).or_insert(*id);
            if *id < *entry {
                *entry = *id;
            }
        }
    }
    for row in rows.iter_mut() {
        if let Some(Cell::Node(rep)) = row.get_mut(rep_col)
            && let Some(&canonical) = min_for_rep.get(rep)
        {
            *rep = canonical;
        }
    }
    rows.sort();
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
    let col_kinds = CatalogService.kinds(relation);
    let cols: Box<[ColumnNumber]> = (0..col_kinds.len())
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Walks all inputs for a single catalog relation fixture and checks decoded rows cell-for-cell.
fn check_one_catalog_relation<I>(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    reader: &mut dyn ryo_language::NumberedReader<Instruments = I>,
    tree: &mut FileTree<I>,
    symbols: &mut Symbols,
    relations_dir: &Path,
    item: super::relations::RelationFixture,
) where
    I: Instruments,
{
    let walk = language.walk();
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
    let col_kinds = CatalogService.kinds(relation);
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let visited = reader.visit(request, tree, symbols, &mut |file, visit_syms| {
            let dfs_map = dfs_order_map(file.tree);
            if let Some(native) = tree_rel {
                let view = TreeView {
                    tree: file.tree,
                    words: file.words,
                    symbols: visit_syms,
                    kinds: &vocabulary.kinds.0,
                    fields: &file.fields.0,
                    source: bytes.as_slice(),
                    shown: &shown,
                    dfs_map: &dfs_map,
                };
                actual_dfs.extend(project_tree_relation(native, &view));
                return;
            }
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &demand, file.fact_words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "answered relation {relation:?} did not answer fixture {shown}: {answer:?}"
            );
            assert_eq!(sink.puts, sink.columns.len(), "every put column stored");
            let lookup = ryo_language::share(file.fact_words);
            let decoded = decode_columns(&sink, col_kinds, &lookup, &bytes, &shown, unknowns);
            actual_raw.extend(decoded.clone());
            actual_dfs.extend(remap_nodes(decoded, &dfs_map));
        });
        assert!(
            visited.is_ok(),
            "walk failed for {relation:?} ({shown}): {visited:?}"
        );
    }
    let mut expected_rows = item.expected.rows;
    normalize_rows(relation, &mut expected_rows);
    let mut actual = if relation == Relation::AnnotationEvaluation {
        actual_raw
    } else {
        actual_dfs
    };
    normalize_rows(relation, &mut actual);
    assert_eq!(
        actual, expected_rows,
        "conformance mismatch for {relation:?} ({folder_name})"
    );
}

/// Put decoded and authored rows in the order and representative numbering of conformance.
pub(crate) fn normalize_rows(relation: Relation, rows: &mut [Vec<Cell>]) {
    rows.sort();
    if matches!(relation, Relation::ExpressionShape | Relation::ConstantKey) {
        canonicalize_representative_column(rows, 1_usize);
    }
}

/// Verifies every catalog relation Python answers cell-for-cell against its `expected.rs`.
fn check_catalog_relation_fixtures(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    relations_dir: &Path,
) {
    let walk = language.walk();
    let all = CatalogService.all();
    let mut reader = walk.open();
    let mut tree = language.tree();
    let mut symbols = Symbols::default();

    let fixtures = catalog_fixtures();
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
        check_one_catalog_relation(
            language,
            &mut *reader,
            &mut tree,
            &mut symbols,
            relations_dir,
            item,
        );
    }
}

/// Verifies Python's named relation `indent-region` cell-for-cell against `indent_region/expected.rs`.
fn check_indent_region_fixture(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    relations_dir: &Path,
) {
    let shown = "indent_region/input.py";
    let actual_rows = std::fs::read(relations_dir.join(shown))
        .map_err(|error| error.to_string())
        .and_then(|bytes| read_indent_region_fixture(language, shown, &bytes));
    let expected = indent_region_expected();
    assert_eq!(
        actual_rows,
        Ok(expected.rows),
        "indent-region rows must match tests/fixtures/relations/indent_region/expected.rs cell-for-cell"
    );
}

/// Decodes the production named relation with the same column and DFS mapping as conformance.
pub(super) fn read_indent_region_fixture(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    shown: &str,
    indent_bytes: &[u8],
) -> Result<Vec<Vec<Cell>>, String> {
    let walk = language.walk();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();
    let mut tree = language.tree();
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
        name_ref_literal(b"indent-region"),
        "python's named relation must be `indent-region`"
    );
    let col_kinds: Vec<CellKind> = indent_decl.columns.iter().map(|col| col.kind).collect();
    let walk_req = WalkRequest {
        path: SourcePath::from(shown),
        file: FileId::from(0_u32),
        source: ByteSlice::from(indent_bytes),
        fields: FieldRequest::Wanted,
    };
    let request = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut actual_rows: Vec<Vec<Cell>> = Vec::new();
    let visited = reader.visit(
        request,
        &mut tree,
        &mut symbols,
        &mut |file, _visit_symbols| {
            let dfs_map = dfs_order_map(file.tree);
            let mut sink = ColumnSink::default();
            let mut sinks: [&mut dyn TableFill; 1] = [&mut sink];
            let req = NamedRequest {
                relations: &[indent_decl],
                words: file.named_words,
            };
            let results = file.facts.named(req, &mut sinks);
            assert_eq!(results.len(), 1_usize, "expected one named relation result");
            assert!(
                matches!(results.first(), Some(Ok(FileRows::Complete))),
                "indent-region named fill must complete: {results:?}"
            );
            let lookup = ryo_language::share(file.named_words);
            let decoded = decode_columns(&sink, &col_kinds, &lookup, indent_bytes, shown, unknowns);
            actual_rows = remap_nodes(decoded, &dfs_map);
        },
    );
    visited.map_err(|error| format!("indent_region walk failed: {error:?}"))?;
    actual_rows.sort();
    Ok(actual_rows)
}

/// Probes every filesystem entry requested by `project_engine` under `workspace_dir`.
fn observe_workspace_entries(
    project_engine: &dyn ryo_language::ProjectEngine,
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
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    raw_files: &[(String, Vec<u8>)],
) -> LoadedManifestCase {
    let project_engine = language.project();
    let walk = language.walk();
    let manifest_names: BTreeSet<&str> = project_engine
        .manifest_names()
        .iter()
        .map(|name| <&str>::from(*name))
        .collect();

    let mut files = Vec::new();
    let mut manifests = Vec::new();
    let mut notes = Vec::new();
    let mut reader = walk.open();
    let mut tree = language.tree();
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
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            };
            let visited = reader.visit(req, &mut tree, &mut symbols, &mut |file, _symbols| {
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
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    capture: &ryo_replay::Capture,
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
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    fixtures: &Path,
    manifest_relations: &[Relation],
) {
    let project_engine = language.project();
    let workspace_dir = fixtures.join("manifests/workspace");
    let mut raw = Vec::new();
    collect_files(&workspace_dir, &workspace_dir, &mut raw);
    let LoadedManifestCase {
        files,
        manifests,
        notes,
    } = load_manifest_case(language, &raw);
    let root_path = RootPath::from(workspace_dir.to_string_lossy().into_owned());
    let empty_observed = ObservedEntries::new(Vec::new());
    let given_inventory = GivenProjectInventory::default();
    let search_scope = workspace_scope();
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(Bytes::as_slice).collect();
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
    let mut out = CapturingManifestWriter::default();
    let resolved = project_engine.project(&base_request, &mut project_symbols, &mut out);
    assert!(
        resolved.is_ok(),
        "workspace project resolve failed: {resolved:?}"
    );
    assert_workspace_package_and_module_rows(&files, &project_symbols, &out);
    assert_workspace_dependency_and_namespace_rows(&files, &project_symbols, &out);
}

/// Verifies `tests/fixtures/manifests/invalid-project` emits exact decoded `ManifestDiagnostic` rows.
fn check_invalid_manifest_fixture(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    fixtures: &Path,
) {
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
    let files = vec![FilePath::from("pyproject.toml".to_owned())];
    let root_path = RootPath::from(invalid_dir.to_string_lossy().into_owned());
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(invalid_text),
    }];
    let note_slices = [ByteSlice::from(&b""[..])];
    let wanted = [Relation::ManifestDiagnostic];
    let observed_entries = ObservedEntries::new(Vec::new());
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
    let mut invalid_out = CapturingManifestWriter::default();
    let invalid_resolved =
        project_engine.project(&invalid_request, &mut invalid_symbols, &mut invalid_out);
    assert!(
        invalid_resolved.is_ok(),
        "invalid-project resolve should emit diagnostics, not hard fail: {invalid_resolved:?}"
    );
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
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    fixtures: &Path,
) {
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

/// Checks registration and the configuration identity of each target version.
fn check_public_api_and_settings() {
    let default_lang = crate::support::contract::FixtureLanguage::linked(QuietKit);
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
        let configured = super::contract::configured_provider(QuietKit, settings);
        assert!(
            configured.is_ok(),
            "factory failed for {version:?}: {:?}",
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
    let reg1 = ryo_python::factory::new(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
        ryo_language::DictionaryFactory::new(QuietKit),
        &mut registrar,
        Settings::default(),
    );
    assert!(reg1.is_ok(), "register failed: {:?}", reg1.err());
    let reg2 = ryo_python::factory::new(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
        ryo_language::DictionaryFactory::new(QuietKit),
        &mut registrar,
        Settings::new(PythonTargetVersion::Py312),
    );
    assert!(
        reg2.is_ok(),
        "registration with Python 3.12 failed: {:?}",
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
pub(crate) fn conformance(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    manifest_dir: &str,
) {
    let fixtures = Path::new(manifest_dir).join("tests/fixtures");
    let relations_dir = fixtures.join("relations");
    check_public_api_and_settings();
    check_catalog_relation_fixtures(language, &relations_dir);
    check_indent_region_fixture(language, &relations_dir);
    check_manifest_fixtures(language, &fixtures);
    let wanted_gate = ryo_language::check_project_wanted_gate(
        language,
        ryo_language::BrokenManifestProbe::Broken {
            path: SourcePath::from("pyproject.toml"),
            text: ByteSlice::from(b"[project\nbroken".as_slice()),
        },
        ryo_language::PerFileSupport::Supported,
    );
    assert!(
        wanted_gate.is_ok(),
        "python project wanted-gate contract failed: {wanted_gate:?}"
    );
    let render_cap = ryo_language::check_render_capability(
        language,
        language.tree(),
        SourcePath::from("probe.py"),
        ByteSlice::from(b"x = 1\n".as_slice()),
        ryo_language::RenderSupport::Supported,
    );
    assert!(
        render_cap.is_ok(),
        "python render capability contract failed: {render_cap:?}"
    );
}

/// Decode complete rows only after the project has finished interning symbols.
struct ManifestAnswers<'a> {
    /// Paths indexed by the file identifiers in the answer.
    files: &'a [FilePath],
    /// Completed project dictionary.
    symbols: &'a Symbols,
    /// Decoded rows by relation.
    rows: BTreeMap<Relation, Vec<String>>,
    /// Partial reports from this project read.
    partials: Vec<String>,
}

/// Capture typed rows using the catalog's own column order.
macro_rules! manifest_answers {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<ryo_language::$row> for ManifestAnswers<'_> {
                fn write(&mut self, row: ryo_language::$row) {
                    let words = <ryo_language::$variant as ryo_language::RelationsItem>::words(row);
                    let answer = manifest_row(Relation::$variant, words.as_ref(), self.files, self.symbols);
                    self.rows.entry(Relation::$variant).or_default().push(answer);
                }
                fn partial(&mut self, cause: ReportText<'_>, missing: Missing) {
                    self.partials.push(format!("{} {missing:?}", <&str>::from(cause)));
                }
                fn partial_at(&mut self, file: FileId, cause: ReportText<'_>, missing: Missing) {
                    self.partials.push(format!("{file:?} {} {missing:?}", <&str>::from(cause)));
                }
            }
        )* )*
    };
}

ryo_language::each_relation!(manifest_answers);

/// Replace local file and symbol identifiers with their provider-visible meaning.
fn manifest_row(
    relation: Relation,
    row: &[ryo_language::CellWord],
    files: &[FilePath],
    symbols: &Symbols,
) -> String {
    use ryo_language::{Cells as _, CellsService, Value};
    let kinds = CatalogService.kinds(relation);
    assert_eq!(kinds.len(), row.len(), "catalog width for {relation:?}");
    let mut cells = Vec::new();
    for (kind, word) in kinds.iter().zip(row) {
        let value = match CellsService.decode(*kind, *word) {
            Value::File(file) => format!("File({:?})", file_text(files, file)),
            Value::Symbol(symbol) => format!("Name({:?})", sym_text(symbols, symbol)),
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

/// Run one requested relation through the public project port and decode every emitted cell.
pub(super) fn replay_manifest(
    language: &crate::support::contract::FixtureLanguage<impl Instruments>,
    loaded: &LoadedManifestCase,
    folder: &str,
    relation: Relation,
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
    let notes: Vec<ByteSlice<'_>> = loaded.notes.iter().map(Bytes::as_slice).collect();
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
        observe_workspace_entries(language.project(), &request, &root)
    } else {
        ObservedEntries::default()
    };
    request.observed_entries = &observed;
    let mut symbols = Symbols::default();
    let mut rows = ryo_language::ProjectFileRows::new();
    let resolved = language
        .project()
        .project(&request, &mut symbols, &mut rows)
        .map_err(|error| error.to_string())?;
    let mut out = ManifestAnswers {
        files: &loaded.files,
        symbols: &symbols,
        rows: BTreeMap::new(),
        partials: Vec::new(),
    };
    rows.drain_into(&mut out);
    if relation == Relation::PackageDependency && !resolved.refused.is_empty() {
        if !out.rows.is_empty() {
            return Err("unexpected rows accompanying a refused package".to_owned());
        }
        let reasons: Vec<_> = resolved
            .refused
            .iter()
            .map(|error| (error.path.as_ref(), error.reason.as_ref()))
            .collect();
        return Ok(format!(
            "refused {reasons:?}\npartials {:?}\n",
            out.partials
        ));
    }
    if out.rows.len() != 1 {
        return Err(format!("expected only the requested {relation:?} relation"));
    }
    let mut answer = out
        .rows
        .remove(&relation)
        .ok_or_else(|| format!("no rows for {relation:?}"))?;
    answer.sort();
    Ok(format!(
        "{}\npartials {:?}\n",
        answer.join("\n"),
        out.partials
    ))
}

/// Exact response promised to an all-column request. The format reader
/// emits a complete batch independent of the requested projection.
pub(super) fn all_columns_extent(relation: Relation) -> ryo_language::FillExtent {
    if matches!(
        relation,
        Relation::FormatSpecification
            | Relation::LiteralExpressionParse
            | Relation::FormatParse
            | Relation::FormatField
            | Relation::RawFormatField
            | Relation::BraceFormatField
            | Relation::BraceFormatParse
    ) {
        ryo_language::FillExtent::Whole
    } else {
        ryo_language::FillExtent::Asked
    }
}
