//! Conformance runner for `idiomatic-sh-ryo-go`:
//! - verifies all 23 catalog relation fixtures against `expected.rs`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - verifies manifest project fixtures (`workspace`, `invalid-module`) with exact decoded rows
//!   for all 6 manifest relations,
//! - walks every pinned `.go` file in `tests/fixtures/suite/`, `tests/fixtures/corpus/`, and
//!   `tests/fixtures/spelled/`, and verifies `unreachable_kinds.tsv` spelled-kind coverage.

use super::observe::Observe as _;
use super::observe::{Cell, Point, QuietKit, offset_to_point};
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::wiring;
use super::{contract, relations};
use crate::support::contract::FixtureLanguage;
use ryo_language::AbsenceCause;
use ryo_language::CatalogServicePort as _;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::UnknownName;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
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
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::RenderSupport;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;
use ryo_language::walk::concepts::parse_memory::types::BrokenManifestProbe;
use ryo_language::walk::concepts::parse_memory::types::HeapBytes;
use ryo_replay::Capture;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
/// Borrowed context for projecting native tree relations from a `FileColumns`.
struct TreeView<'a> {
    /// Finished file tree.
    tree: &'a FileColumns,
    /// Numbered token words slice.
    words: &'a [Symbol],
    /// Symbol arena holding numbered token spellings.
    symbols: &'a Symbols,
    /// Grammar kind names.
    kinds: &'a [NameText<'static>],
    /// Grammar field names.
    fields: &'a [NameText<'static>],
    /// Raw source bytes.
    source: &'a [u8],
    /// Display path for `file` column.
    shown: &'a str,
    /// Pre-order DFS remap table.
    dfs_map: &'a [u32],
}

/// Native tree relation kind for direct projection from `FileColumns`.
#[derive(Clone, Copy)]
enum TreeRelation {
    /// Own syntax tree nodes/tokens.
    SyntaxTree,
    /// Own syntax parent-child edges.
    SyntaxChild,
    /// Full semantic tree.
    SemanticSyntax,
    /// Full semantic parent-child edges.
    SemanticChild,
}

/// Projects one of the four native tree relations into sorted `Cell` rows.
fn project_tree_relation(relation: TreeRelation, view: &TreeView<'_>) -> Vec<Vec<Cell>> {
    let total = usize::from(FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(FileSummary::from(view.tree).own_end))
        .unwrap_or(total)
        .min(total);
    let (limit, is_tree) = match relation {
        TreeRelation::SyntaxTree => (own, true),
        TreeRelation::SyntaxChild => (own, false),
        TreeRelation::SemanticSyntax => (total, true),
        TreeRelation::SemanticChild => (total, false),
    };
    let mut rows = Vec::new();
    if is_tree {
        for raw in 0..limit {
            let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            let kind_idx = usize::from(u16::from(Element::from((view.tree, pos)).kind));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
            let word_text = if sym == Symbol::NO_SYMBOL {
                String::new()
            } else {
                match wiring::table(QuietKit).text_of(
                    view.symbols,
                    ByteSlice::from(view.source),
                    sym,
                ) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = Element::from((view.tree, pos)).span;
            let id = view.dfs_map.get(raw).copied().unwrap_or_default();
            rows.push(vec![
                Cell::Node(id),
                Cell::Name(kind_text),
                Cell::Name(word_text),
                Cell::File(view.shown.to_owned()),
                Cell::Span(
                    offset_to_point(view.source, span.start),
                    offset_to_point(view.source, span.end),
                ),
            ]);
        }
    } else {
        for raw in 0..limit {
            let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            let parent = Element::from((view.tree, pos)).parent;
            if parent == pos {
                continue;
            }
            let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
            if parent_raw >= limit {
                continue;
            }
            let parent_id = view.dfs_map.get(parent_raw).copied().unwrap_or_default();
            let child_id = view.dfs_map.get(raw).copied().unwrap_or_default();
            let ordinal = Integer::from(i64::from(u32::from(
                Element::from((view.tree, pos)).ordinal,
            )));
            let field_idx = usize::from(u16::from(Element::from((view.tree, pos)).field));
            let field_text = view
                .fields
                .get(field_idx)
                .map_or("none", |name| <&str>::from(*name))
                .to_owned();
            rows.push(vec![
                Cell::Node(parent_id),
                Cell::Node(child_id),
                Cell::Number(ordinal),
                Cell::Name(field_text),
                Cell::File(view.shown.to_owned()),
            ]);
        }
    }
    check_physical_order(relation, view, &rows);
    rows.sort();
    rows
}

/// Check each fixture's unique logical row ids before the content comparison sorts them.
fn check_physical_order(relation: TreeRelation, view: &TreeView<'_>, rows: &[Vec<Cell>]) {
    // DFS ids in physical row order at 815b9c384. The child relation omits the root.
    let expected: &[u32] = match relation {
        TreeRelation::SyntaxTree
            if view.source == include_bytes!("../fixtures/relations/syntax_tree/input.go") =>
        {
            &[
                0, 3, 6, 7, 10, 12, 14, 15, 18, 22, 23, 24, 27, 30, 33, 34, 39, 42, 45, 48, 49, 54,
                59, 62, 1, 2, 4, 5, 8, 9, 11, 13, 16, 17, 19, 20, 21, 25, 26, 28, 29, 31, 32, 35,
                36, 37, 38, 40, 41, 43, 44, 46, 47, 50, 51, 52, 53, 55, 56, 57, 58, 60, 61, 63, 64,
                65, 66,
            ]
        }
        TreeRelation::SyntaxChild
            if view.source == include_bytes!("../fixtures/relations/syntax_child/input.go") =>
        {
            &[
                3, 6, 9, 10, 15, 16, 18, 21, 24, 28, 32, 33, 36, 38, 39, 42, 44, 48, 50, 52, 53,
                56, 60, 61, 62, 65, 68, 71, 72, 75, 76, 81, 1, 2, 4, 5, 7, 8, 11, 12, 13, 14, 17,
                19, 20, 22, 23, 25, 26, 27, 29, 30, 31, 34, 35, 37, 40, 41, 43, 45, 46, 47, 49, 51,
                54, 55, 57, 58, 59, 63, 64, 66, 67, 69, 70, 73, 74, 77, 78, 79, 80, 82, 83, 84, 85,
                86,
            ]
        }
        TreeRelation::SyntaxTree
        | TreeRelation::SyntaxChild
        | TreeRelation::SemanticSyntax
        | TreeRelation::SemanticChild => return,
    };
    let column = usize::from(matches!(relation, TreeRelation::SyntaxChild));
    assert_eq!(rows.len(), expected.len(), "{}", view.shown);
    for (row, &id) in rows.iter().zip(expected) {
        assert_eq!(row.get(column), Some(&Cell::Node(id)), "{}", view.shown);
    }
}

/// Mutable reader and column buffers retained across conformance inputs.
pub(super) struct FixtureReader<R> {
    /// Provider-owned numbered reader.
    reader: R,

    /// Per-reader syntax symbols.
    symbols: Symbols,
    /// Recycled column buffers.
    sink: ColumnSink,
}

impl<R: NumberedReader> FixtureReader<R> {
    /// Open the production walk port for this group of fixture inputs.
    pub(super) fn new(reader: R) -> Self {
        Self {
            reader,

            symbols: Symbols::default(),
            sink: ColumnSink::default(),
        }
    }

    /// Decode one selected relation through the same walk and fact ports used in conformance.
    pub(super) fn read(
        &mut self,
        linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
        relation: Relation,
        shown: &str,
        bytes: &[u8],
        seen_spelled: &mut BTreeSet<String>,
    ) -> Result<Vec<Vec<Cell>>, String> {
        let walk = linked.as_ref().walk.as_ref();
        let vocabulary = walk.vocabulary();
        let unknowns = walk.unknown_reasons();
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut actual_rows: Option<Vec<Vec<Cell>>> = None;

        super::tables_fake::check_file(
            &mut self.reader,
            visit,
            &mut self.symbols,
            Decode {
                sink: &mut self.sink,
                seen_spelled,
                shown,
                bytes,
                relation,
                vocabulary: &vocabulary,
                unknowns,
                actual_rows: &mut actual_rows,
            },
        )
        .map_err(|err| format!("walk fixture {shown} failed: {err:?}"))?;
        actual_rows.ok_or_else(|| format!("visit did not run for {shown}"))
    }
}

/// Checks all 23 catalog relation fixtures in `tests/fixtures/relations/<name>/`.
fn check_relation_fixtures(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    let mut reader = FixtureReader::new(linked.as_ref().walk.open());

    for fixture in relations::catalog_fixtures() {
        let folder = fixture.expected.relation;
        let rel = fixture.relation;
        let (input_path, shown) = if matches!(rel, Relation::Entry | Relation::Mapping) {
            (
                fixtures_root.join(format!("relations/{folder}/input.go.mod")),
                format!("{folder}/go.mod"),
            )
        } else {
            (
                fixtures_root.join(format!("relations/{folder}/input.go")),
                format!("{folder}/input.go"),
            )
        };
        let bytes = std::fs::read(&input_path)
            .map_err(|err| format!("read {}: {err}", input_path.display()))?;
        let got = reader.read(linked, fixture.relation, &shown, &bytes, seen_spelled)?;
        assert_eq!(
            got, fixture.expected.reading.rows,
            "conformance row mismatch for relation `{folder}` ({rel:?})"
        );
    }
    Ok(())
}

/// Verifies exact `(walk.coverage, project.coverage)` for every catalog relation.
fn check_catalog_coverage(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) {
    let walk = linked.as_ref().walk.as_ref();
    let project = linked.as_ref().project.as_ref();
    let mut walk_answered = 0_usize;
    let mut project_answered = 0_usize;
    for &rel in ryo_provider_fixtures::catalog(QuietKit).all() {
        let walk_cov = walk.coverage(rel);
        let project_cov = project.coverage(rel);
        if walk_cov == Coverage::Answers {
            walk_answered += 1;
            assert_eq!(
                project_cov,
                Coverage::Elsewhere,
                "walk-answered {rel:?} must be Coverage::Elsewhere on project"
            );
        }
        if project_cov == Coverage::Answers {
            project_answered += 1;
            assert_eq!(
                walk_cov,
                Coverage::Elsewhere,
                "project-answered {rel:?} must be Coverage::Elsewhere on walk"
            );
        }
    }
    assert_eq!(
        walk_answered, 23,
        "go walk must answer exactly 23 catalog relations"
    );
    assert_eq!(
        project_answered, 6,
        "go project must answer exactly 6 manifest catalog relations"
    );
    for absent_manifest in [
        Relation::ModuleIdentity,
        Relation::ProjectNamespaceMembership,
    ] {
        assert_eq!(
            walk.coverage(absent_manifest),
            Coverage::Elsewhere,
            "{absent_manifest:?} must be Elsewhere on walk"
        );
        assert_eq!(
            project.coverage(absent_manifest),
            Coverage::Absent(AbsenceCause::NotYetRead),
            "{absent_manifest:?} must be Absent(NotYetRead) on project"
        );
    }
}

/// Recursively collects file paths relative to `base` under `dir`.
fn collect_files(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|err| format!("read {}: {err}", dir.display()))?;
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry in {}: {err}", dir.display()))?;
        let path = item.path();
        if path.is_dir() {
            collect_files(base, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push(rel.to_path_buf());
        } else {
            // Path outside `base` is ignored.
        }
    }
    Ok(())
}

/// Helper building `Cell::File`.
fn m_file(path: &str) -> Cell {
    Cell::File(path.to_owned())
}

/// Helper building `Cell::Name`.
fn m_name(text: &str) -> Cell {
    Cell::Name(text.to_owned())
}

/// Helper building `Cell::Span`.
const fn m_span(from: (u32, u32), to: (u32, u32)) -> Cell {
    Cell::Span(
        Point {
            line: from.0,
            column: from.1,
        },
        Point {
            line: to.0,
            column: to.1,
        },
    )
}

/// Helper building one `PackageDependency` decoded row.
fn dep_row(
    (source, target): (&str, &str),
    (binding, package, kind, condition): (&str, &str, &str, &str),
    optional: bool,
    (origin, requirement): (&str, &str),
    exact: bool,
    (branch, tag, revision, interpreter, catalog, replacement): (
        &str,
        &str,
        &str,
        &str,
        &str,
        &str,
    ),
) -> Vec<Cell> {
    vec![
        m_file(source),
        m_file(target),
        m_name(binding),
        m_name(package),
        m_name(kind),
        m_name(condition),
        Cell::Flag(optional),
        m_name(origin),
        m_name(requirement),
        Cell::Flag(exact),
        m_name(branch),
        m_name(tag),
        m_name(revision),
        m_name(interpreter),
        m_name(catalog),
        m_name(replacement),
    ]
}

/// Full exact expected manifest tables for one Go project fixture case.
struct ManifestCaseExpectation {
    /// Directory name under `tests/fixtures/manifests/`.
    name: &'static str,
    /// Whether `resolved.refused` is expected to be non-empty.
    expect_refused: bool,
    /// Expected `PackageDependency` rows.
    deps: Vec<Vec<Cell>>,
    /// Expected `WorkspaceMember` rows.
    members: Vec<Vec<Cell>>,
    /// Expected `FilePackage` rows.
    file_packages: Vec<Vec<Cell>>,
    /// Expected `SourceDependency` rows.
    source_deps: Vec<Vec<Cell>>,
    /// Expected `AnalyzedSource` rows.
    analyzed: Vec<Vec<Cell>>,
    /// Expected `ManifestDiagnostic` rows.
    diagnostics: Vec<Vec<Cell>>,
}

/// Expected tables for `manifests/workspace/`.
fn workspace_expectation() -> ManifestCaseExpectation {
    let mut deps = vec![
        dep_row(
            ("app/go.mod", "libs/core/go.mod"),
            ("example.com/core", "example.com/core", "normal", ""),
            false,
            ("registry", "v1.2.0"),
            false,
            ("", "", "", "", "", ""),
        ),
        dep_row(
            ("app/go.mod", "libs/util/go.mod"),
            ("example.com/util", "example.com/util", "normal", ""),
            false,
            ("registry", "v0.1.0"),
            false,
            ("", "", "", "", "", ""),
        ),
        dep_row(
            ("app/go.mod", ""),
            ("github.com/other/lib", "github.com/other/lib", "normal", ""),
            false,
            ("registry", "v1.0.0"),
            false,
            ("", "", "", "", "", "github.com/fork/lib v1.0.1"),
        ),
        dep_row(
            ("libs/core/go.mod", "libs/util/go.mod"),
            ("example.com/util", "example.com/util", "normal", ""),
            false,
            ("path", "v0.1.0"),
            false,
            ("", "", "", "", "", "../util"),
        ),
    ];
    deps.sort();

    let mut members = vec![
        vec![m_file("go.work"), m_file("app/go.mod")],
        vec![m_file("go.work"), m_file("libs/core/go.mod")],
        vec![m_file("go.work"), m_file("libs/util/go.mod")],
    ];
    members.sort();

    let mut file_packages = vec![
        vec![m_file("app/go.mod"), m_file("app/go.mod")],
        vec![m_file("app/internal/greet/greet.go"), m_file("app/go.mod")],
        vec![m_file("app/main.go"), m_file("app/go.mod")],
        vec![m_file("libs/core/core.go"), m_file("libs/core/go.mod")],
        vec![m_file("libs/core/go.mod"), m_file("libs/core/go.mod")],
        vec![m_file("libs/util/go.mod"), m_file("libs/util/go.mod")],
        vec![m_file("libs/util/util.go"), m_file("libs/util/go.mod")],
    ];
    file_packages.sort();

    let source_deps = vec![vec![
        m_file("app/main.go"),
        m_file("app/internal/greet/greet.go"),
        m_span((6, 2), (6, 34)),
        m_name("\"example.com/app/internal/greet\""),
    ]];

    let mut analyzed = vec![
        vec![m_file("app/internal/greet/greet.go")],
        vec![m_file("app/main.go")],
        vec![m_file("libs/core/core.go")],
        vec![m_file("libs/util/util.go")],
    ];
    analyzed.sort();

    let diagnostics = vec![vec![
        m_file("skip/go.mod"),
        m_span((1, 1), (1, 1)),
        m_name("file-origin"),
        m_name("parse"),
        m_name("go-module"),
        m_name("invalid-go-mod"),
        m_name("the go.mod has no module directive"),
    ]];

    ManifestCaseExpectation {
        name: "workspace",
        expect_refused: true,
        deps,
        members,
        file_packages,
        source_deps,
        analyzed,
        diagnostics,
    }
}

/// Expected tables for `manifests/invalid-module/`.
fn invalid_module_expectation() -> ManifestCaseExpectation {
    let diagnostics = vec![vec![
        m_file("go.mod"),
        m_span((1, 1), (1, 1)),
        m_name("file-origin"),
        m_name("parse"),
        m_name("go-module"),
        m_name("invalid-go-mod"),
        m_name("line 3: the `require (` block is not closed"),
    ]];
    ManifestCaseExpectation {
        name: "invalid-module",
        expect_refused: true,
        deps: Vec::new(),
        members: Vec::new(),
        file_packages: Vec::new(),
        source_deps: Vec::new(),
        analyzed: Vec::new(),
        diagnostics,
    }
}

/// Files, manifests, raw bytes, and `.go` notes collected for one manifest fixture.
pub(super) struct LoadedManifestCase {
    /// Relative paths for every file in the fixture.
    files: Vec<FilePath>,
    /// Raw file bytes aligned with `files`.
    file_bytes: Vec<Vec<u8>>,
    /// Every `go.mod` / `go.work` manifest in the fixture.
    manifests: Vec<ManifestFile>,
    /// Encoded file notes aligned with `files`.
    notes: Vec<Bytes>,
}

/// Loads files, manifests, raw bytes, and `.go` notes for one manifest fixture case.
fn load_manifest_case<R>(
    reader: &mut R,

    walk_symbols: &mut Symbols,
    case_name: &str,
    root: &Path,
    replay: Option<(&Capture, &str)>,
) -> Result<LoadedManifestCase, String>
where
    R: NumberedReader,
{
    let mut rels = Vec::new();
    collect_files(root, root, &mut rels)?;
    rels.sort();
    let mut files = Vec::new();
    let mut file_bytes = Vec::new();
    let mut manifests = Vec::new();
    let mut notes = Vec::new();
    for (idx, stored) in rels.iter().enumerate() {
        let rel_str = stored.to_string_lossy().replace('\\', "/");
        let raw_bytes = std::fs::read(root.join(stored))
            .map_err(|err| format!("read fixture file {rel_str}: {err}"))?;
        let rel_str = ryo_replay::rows::manifest_input(replay, rel_str, &raw_bytes)?;
        let rel = Path::new(&rel_str);
        if matches!(
            rel.file_name().and_then(|name| name.to_str()),
            Some("go.mod" | "go.work")
        ) {
            let text = String::from_utf8(raw_bytes.clone())
                .map_err(|err| format!("utf8 manifest {rel_str}: {err}"))?;
            manifests.push(ManifestFile {
                path: FilePath::from(rel_str.clone()),
                text: ManifestText::from(text),
            });
        }
        let mut note = Bytes::default();
        if rel.extension().and_then(|ext| ext.to_str()) == Some("go") {
            let visit = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_str.as_str()),
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    source: ByteSlice::from(raw_bytes.as_slice()),
                    fields: FieldRequest::Unwanted,
                    fills: FillDemand::Unwanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            };
            reader
                .visit(visit, walk_symbols, &mut |file, _syms| {
                    note = file.notes.clone();
                })
                .map_err(|err| format!("walk note for {case_name}/{rel_str}: {err:?}"))?;
        }
        files.push(FilePath::from(rel_str));
        file_bytes.push(raw_bytes);
        notes.push(note);
    }
    Ok(LoadedManifestCase {
        files,
        file_bytes,
        manifests,
        notes,
    })
}

/// Runs manifest project fixtures (`workspace`, `invalid-module`) through `linked.as_ref().project.as_ref()`,
/// verifying exact decoded rows for all 6 manifest relations.
fn check_manifest_fixtures(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures_root: &Path,
) -> Result<(), String> {
    let manifests_root = fixtures_root.join("manifests");
    let mut reader = linked.as_ref().walk.as_ref().open();
    let mut walk_symbols = Symbols::default();
    for expected in [workspace_expectation(), invalid_module_expectation()] {
        let case_name = expected.name;
        let root = manifests_root.join(case_name);
        let loaded = load_manifest_case(&mut reader, &mut walk_symbols, case_name, &root, None)?;
        let root_path = RootPath::from(root.to_string_lossy().into_owned());
        let search_scope = ProjectSearchScope::default();
        let given_inventory = GivenProjectInventory::default();
        let observed_entries = ObservedEntries::default();
        let note_slices: Vec<ByteSlice<'_>> = loaded.notes.iter().map(ByteSlice::from).collect();
        let wanted = [
            Relation::PackageDependency,
            Relation::WorkspaceMember,
            Relation::FilePackage,
            Relation::SourceDependency,
            Relation::AnalyzedSource,
            Relation::ManifestDiagnostic,
        ];
        let req = ProjectRequest {
            root: &root_path,
            repository: Repository::Disk,
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &observed_entries,
            manifests: &loaded.manifests,
            files: &loaded.files,
            notes: &note_slices,
            wanted: &wanted,
        };
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::default();
        let mut out = super::tables_fake::collect();
        let resolved = linked
            .as_ref()
            .project
            .as_ref()
            .project(&req, &mut symbols, &mut rows)
            .map_err(|err| format!("manifest fixture {case_name} failed: {err}"))?;
        let _delivered = Delivery::from((&mut rows, &mut out));
        let file_strs: Vec<&str> = loaded.files.iter().map(AsRef::<str>::as_ref).collect();
        let decode = |rel| {
            contract::decoded_collected_with_bytes(
                &out,
                &symbols,
                &file_strs,
                &loaded.file_bytes,
                "",
                rel,
            )
        };
        assert_eq!(
            !resolved.refused.is_empty(),
            expected.expect_refused,
            "manifest fixture {case_name}: unexpected refused state: {:?}",
            resolved.refused
        );
        assert_eq!(
            decode(Relation::PackageDependency),
            expected.deps,
            "manifest fixture {case_name}: PackageDependency rows mismatch"
        );
        assert_eq!(
            decode(Relation::WorkspaceMember),
            expected.members,
            "manifest fixture {case_name}: WorkspaceMember rows mismatch"
        );
        assert_eq!(
            decode(Relation::FilePackage),
            expected.file_packages,
            "manifest fixture {case_name}: FilePackage rows mismatch"
        );
        assert_eq!(
            decode(Relation::SourceDependency),
            expected.source_deps,
            "manifest fixture {case_name}: SourceDependency rows mismatch"
        );
        assert_eq!(
            decode(Relation::AnalyzedSource),
            expected.analyzed,
            "manifest fixture {case_name}: AnalyzedSource rows mismatch"
        );
        assert_eq!(
            decode(Relation::ManifestDiagnostic),
            expected.diagnostics,
            "manifest fixture {case_name}: ManifestDiagnostic rows mismatch"
        );
    }
    Ok(())
}

/// Walks every `.go` file in `tests/fixtures/suite/`, `tests/fixtures/corpus/`, and
/// `tests/fixtures/spelled/`, checking that every walk succeeds and fills every non-tree relation.
fn check_corpus_suite_and_spelled(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let answered: Vec<Relation> = ryo_provider_fixtures::catalog(QuietKit)
        .all()
        .iter()
        .copied()
        .filter(|rel| {
            walk.coverage(*rel) == Coverage::Answers
                && !matches!(
                    rel,
                    Relation::SyntaxTree
                        | Relation::SyntaxChild
                        | Relation::SemanticSyntax
                        | Relation::SemanticChild
                )
        })
        .collect();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    let mut needs = answered.clone();
    needs.push(Relation::SyntaxTree);
    let mut walked_count = 0_usize;
    for dir_name in ["suite", "corpus", "spelled"] {
        let dir = fixtures_root.join(dir_name);
        let mut rels = Vec::new();
        collect_files(&dir, &dir, &mut rels)?;
        rels.sort();
        for rel in rels {
            if rel.extension().and_then(|ext| ext.to_str()) != Some("go") {
                continue;
            }
            let full = dir.join(&rel);
            let bytes =
                std::fs::read(&full).map_err(|err| format!("read {}: {err}", full.display()))?;
            let shown = format!("{dir_name}/{}", rel.to_string_lossy().replace('\\', "/"));
            let visit = VisitRequest {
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

            super::tables_fake::check_file(
                &mut reader,
                visit,
                &mut symbols,
                Corpus {
                    sink: &mut sink,
                    answered: &answered,
                    vocabulary: &vocabulary,
                    seen_spelled,
                    shown: &shown,
                },
            )
            .map_err(|err| format!("walk of {shown} failed: {err:?}"))?;
            walked_count += 1;
        }
    }
    assert!(
        walked_count >= 25,
        "expected at least 25 suite/corpus/spelled Go files, walked {walked_count}"
    );
    Ok(())
}

/// Runs the complete Go conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let mut seen_spelled = BTreeSet::new();
    check_catalog_coverage(&linked);
    check_relation_fixtures(&linked, &fixtures_root, &mut seen_spelled)?;
    check_manifest_fixtures(&linked, &fixtures_root)?;
    check_corpus_suite_and_spelled(&linked, &fixtures_root, &mut seen_spelled)?;
    let unreachable = contract::load_unreachable_kinds(&fixtures_root)?;
    contract::verify_spelled_kind_coverage(&linked, &seen_spelled, &unreachable)?;
    let mut heap_reads = 0_usize;
    let project =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_project_wanted_gate(
            BrokenManifestProbe::Broken {
                path: SourcePath::from("go.mod"),
                text: ByteSlice::from(b"module [broken\n".as_slice()),
            },
            PerFileSupport::Unsupported,
        );
    assert_eq!(
        heap_reads, 0,
        "project check must not perform heap measurements"
    );
    project.map_err(|err| format!("go project wanted-gate contract failed: {err}"))?;
    let render =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_render_capability(
            SourcePath::from("probe.go"),
            ByteSlice::from(b"package main\n".as_slice()),
            RenderSupport::Unsupported,
        );
    assert_eq!(
        heap_reads, 0,
        "render check must not perform heap measurements"
    );
    render.map_err(|err| format!("go render capability contract failed: {err}"))?;
    Ok(())
}

/// Prepare the same input inventory and walk notes used by the project's conformance cases.
pub(super) fn load_replay_manifest(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    capture: &Capture,
    folder: &str,
) -> Result<LoadedManifestCase, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(folder);
    load_manifest_case(
        &mut linked.as_ref().walk.as_ref().open(),
        &mut Symbols::default(),
        folder,
        &root,
        Some((capture, folder)),
    )
}

ryo_replay::decoded_manifest_rows!(
    LoadedManifestCase,
    contract::decoded_collected_with_bytes,
    ryo_provider_fixtures::collect
);

/// Inputs and observations for a single decode visit.
struct Decode<'a> {
    /// Reusable column storage.
    sink: &'a mut ColumnSink,
    /// Syntax names observed across files.
    seen_spelled: &'a mut BTreeSet<String>,
    /// The displayed fixture path.
    shown: &'a str,
    /// The original source.
    bytes: &'a [u8],
    /// The relation checked against the independent answer.
    relation: Relation,
    /// Names fixed at registration.
    vocabulary: &'a WalkVocabulary,
    /// Known reasons for an unknown symbol.
    unknowns: &'a [UnknownName],
    /// Destination of the sorted decoded rows.
    actual_rows: &'a mut Option<Vec<Vec<Cell>>>,
}
impl CheckFile for Decode<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            sink,
            seen_spelled,
            shown,
            bytes,
            relation,
            vocabulary,
            unknowns,
            actual_rows,
        } = self;

        contract::record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
        let dfs_map = super::observe::dfs_order_map(file.tree);
        let tree_rel = if relation == Relation::SyntaxTree {
            Some(TreeRelation::SyntaxTree)
        } else if relation == Relation::SyntaxChild {
            Some(TreeRelation::SyntaxChild)
        } else if relation == Relation::SemanticSyntax {
            Some(TreeRelation::SemanticSyntax)
        } else if relation == Relation::SemanticChild {
            Some(TreeRelation::SemanticChild)
        } else {
            None
        };
        if let Some(kind) = tree_rel {
            let view = TreeView {
                tree: file.tree,
                words: file.words,
                symbols,
                kinds: &vocabulary.kinds.0,
                fields: &file.fields.0,
                source: bytes,
                shown,
                dfs_map: &dfs_map,
            };
            *actual_rows = Some(project_tree_relation(kind, &view));
        } else {
            sink.recycle();
            let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
            let demand = contract::all_columns(kinds.len());
            let answer = super::tables_fake::fill(facts, relation, &demand, file.fact_words, sink);
            let shape = ryo_replay::rows::validate_fill(
                relation,
                &answer,
                &FactAnswer::Answered(FillExtent::Asked),
                &sink.columns,
                kinds.len(),
            );
            assert!(shape.is_ok(), "{shown}: {shape:?}");
            let lookup = &*file.fact_words;
            let decoded = super::observe::decode_columns(
                &sink.columns,
                kinds,
                lookup,
                bytes,
                shown,
                unknowns,
            );
            *actual_rows = Some(super::observe::remap_nodes(decoded, &dfs_map));
        }
    }
}

/// Inputs and observations for a single corpus visit.
struct Corpus<'a> {
    /// Reusable column storage.
    sink: &'a mut ColumnSink,
    /// Relations supported by this worker.
    answered: &'a [Relation],
    /// Names fixed at registration.
    vocabulary: &'a WalkVocabulary,
    /// Syntax names observed across files.
    seen_spelled: &'a mut BTreeSet<String>,
    /// The displayed fixture path.
    shown: &'a str,
}
impl CheckFile for Corpus<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            sink,
            answered,
            vocabulary,
            seen_spelled,
            shown,
        } = self;

        contract::record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
        for &relation in answered {
            sink.recycle();
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let answer = super::tables_fake::fill(facts, relation, &demand, file.fact_words, sink);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "fixture {shown} unexpectedly refused {relation:?}: {answer:?}"
            );
        }
    }
}
