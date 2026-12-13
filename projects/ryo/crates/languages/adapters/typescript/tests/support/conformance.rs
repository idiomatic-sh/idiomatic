//! Conformance runner for `idiomatic-sh-ryo-typescript`:
//! - verifies all 35 catalog relation fixtures against `tests/fixtures/relations/*/expected.rs`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - verifies manifest project fixtures (`workspace`, `invalid-manifest`),
//! - walks every pinned file in `tests/fixtures/spelled/`, `tests/fixtures/suite/`, and `tests/fixtures/corpus/`.

use super::contract::{
    Cell, Point, QuietKit, all_columns, decode_columns, decoded_collected_with_bytes,
    load_unreachable_kinds, offset_to_point, record_spelled_kinds, verify_spelled_kind_coverage,
};
use super::relations::catalog_fixtures;
use super::tables_fake::{Collect, ColumnSink};
use ryo_language::Connected as _;
use ryo_language::ParseMemory as _;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Catalog as _, CatalogService, Coverage, FieldRequest, FileId,
    FilePath, FileTree, GivenProjectInventory, Integer, LanguageNaming, ManifestFile, ManifestText,
    NO_SYMBOL, NameText, NoteRequest, ObservedEntries, Position, ProjectRequest,
    ProjectSearchScope, Recognition, Relation, Repository, RootPath, SourcePath, Symbol,
    SymbolTable as _, SymbolTableService, SymbolText, Symbols, TreeRead as _, VisitRequest,
    WalkRequest, WordRequest,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Maps every `FileTree` position to its DFS pre-order index (matching `expected.rs` node numbering).
fn dfs_order_map(tree: &FileTree<impl ryo_language::Instruments>) -> Vec<u32> {
    let total = usize::from(tree.element_count());
    let mut map = vec![0_u32; total];
    let mut next = 0_u32;
    let mut visited = vec![false; total];
    let mut stack: Vec<Position> = Vec::new();
    if total > 0 {
        stack.push(Position::from(0_u32));
    }
    while let Some(pos) = stack.pop() {
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        if idx >= total || visited.get(idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(idx) {
            *slot = true;
        }
        if let Some(slot) = map.get_mut(idx) {
            *slot = next;
        }
        next = next.saturating_add(1);
        for &child in tree.children_of(pos).iter().rev() {
            stack.push(child);
        }
    }
    for raw in 0..total {
        if visited.get(raw).copied().unwrap_or(true) {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let parent = tree.parent_of(pos);
        let parent_idx = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
        if parent == pos || visited.get(parent_idx).copied().unwrap_or(false) {
            stack.push(pos);
            while let Some(cur) = stack.pop() {
                let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                if idx >= total || visited.get(idx).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(slot) = visited.get_mut(idx) {
                    *slot = true;
                }
                if let Some(slot) = map.get_mut(idx) {
                    *slot = next;
                }
                next = next.saturating_add(1);
                for &child in tree.children_of(cur).iter().rev() {
                    stack.push(child);
                }
            }
        }
    }
    map
}

/// Remaps `Cell::Node(pos)` cells in `rows` through `dfs_map` and sorts the resulting rows.
fn remap_nodes(rows: Vec<Vec<Cell>>, dfs_map: &[u32]) -> Vec<Vec<Cell>> {
    let mut out: Vec<Vec<Cell>> = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| match cell {
                    Cell::Node(pos) => {
                        if pos >= 0xC000_0000_u32 {
                            let base = u32::try_from(dfs_map.len()).unwrap_or(u32::MAX);
                            Cell::Node(base.saturating_add(pos - 0xC000_0000_u32))
                        } else if pos & 0x8000_0000 != 0 {
                            Cell::Node(pos)
                        } else {
                            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
                            let mapped = dfs_map.get(idx).copied().unwrap_or(pos);
                            Cell::Node(mapped)
                        }
                    }
                    Cell::Unlocated
                    | Cell::Name(_)
                    | Cell::Unknown(_)
                    | Cell::File(_)
                    | Cell::Span(_, _)
                    | Cell::Number(_)
                    | Cell::Flag(_) => cell,
                })
                .collect()
        })
        .collect();
    out.sort();
    out
}

/// Borrowed context for projecting tree relations (`SyntaxTree`, `SyntaxChild`, `SemanticSyntax`,
/// `SemanticChild`) from a `FileTree`.
struct TreeView<'a, I> {
    /// Finished file tree.
    tree: &'a FileTree<I>,
    /// Per-element token words.
    words: &'a [Symbol],
    /// Symbol table for resolving token text.
    symbols: &'a Symbols,
    /// Grammar kind names.
    kinds: &'a [NameText<'static>],
    /// Grammar field names.
    fields: &'a [NameText<'static>],
    /// Raw file bytes.
    source: &'a [u8],
    /// Fixture path string (`"<folder>/input.<ext>"`).
    shown: &'a str,
}

/// Native tree relation kind for direct projection from `FileTree`.
#[derive(Clone, Copy)]
enum NativeTreeRelation {
    /// `SyntaxTree`: all nodes and tokens.
    SyntaxTree,
    /// `SyntaxChild`: all parent->child edges.
    SyntaxChild,
    /// `SemanticSyntax`: non-trivia nodes and tokens.
    SemanticSyntax,
    /// `SemanticChild`: non-trivia parent->child edges.
    SemanticChild,
}

/// Projects one of the four native tree relations from `view` into `Vec<Vec<Cell>>`.
fn project_tree_relation(
    view: &TreeView<'_, impl ryo_language::Instruments>,
    which: NativeTreeRelation,
) -> Vec<Vec<Cell>> {
    let total = usize::from(view.tree.element_count());
    let own = usize::try_from(u32::from(view.tree.own_end()))
        .unwrap_or(total)
        .min(total);
    let (limit, is_tree) = match which {
        NativeTreeRelation::SyntaxTree => (own, true),
        NativeTreeRelation::SyntaxChild => (own, false),
        NativeTreeRelation::SemanticSyntax => (total, true),
        NativeTreeRelation::SemanticChild => (total, false),
    };
    let mut rows = Vec::new();
    if is_tree {
        for raw in 0..limit {
            let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            let kind_idx = usize::from(u16::from(view.tree.kind_of(pos)));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(NO_SYMBOL);
            let text = if sym == NO_SYMBOL {
                String::new()
            } else {
                match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.source), sym) {
                    SymbolText::Text(val) => <&str>::from(val).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = view.tree.span_of(pos);
            rows.push(vec![
                Cell::Node(u32::from(pos)),
                Cell::Name(kind_text),
                Cell::Name(text),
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
            let parent = view.tree.parent_of(pos);
            if parent == pos {
                continue;
            }
            let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
            if parent_raw >= limit {
                continue;
            }
            let ordinal = Integer::from(i64::from(u32::from(view.tree.ordinal_of(pos))));
            let field_idx = usize::from(u16::from(view.tree.field_of(pos)));
            let field_text = view
                .fields
                .get(field_idx)
                .map_or("none", |name| <&str>::from(*name))
                .to_owned();
            rows.push(vec![
                Cell::Node(u32::from(parent)),
                Cell::Node(u32::from(pos)),
                Cell::Number(ordinal),
                Cell::Name(field_text),
                Cell::File(view.shown.to_owned()),
            ]);
        }
    }
    rows
}

/// Walks one fixture input file and decodes all rows of `relation`, remapping node ids to DFS order.
pub(super) fn read_relation_file(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    relation: Relation,
    shown: &str,
    source: &[u8],
    seen_spelled: &mut BTreeSet<String>,
) -> Result<Vec<Vec<Cell>>, String> {
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(shown),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut actual: Vec<Vec<Cell>> = Vec::new();
    let mut called = false;
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, syms| {
            called = true;
            record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
            let dfs = dfs_order_map(file.tree);
            let native = if relation == Relation::SyntaxTree {
                Some(NativeTreeRelation::SyntaxTree)
            } else if relation == Relation::SyntaxChild {
                Some(NativeTreeRelation::SyntaxChild)
            } else if relation == Relation::SemanticSyntax {
                Some(NativeTreeRelation::SemanticSyntax)
            } else if relation == Relation::SemanticChild {
                Some(NativeTreeRelation::SemanticChild)
            } else {
                None
            };
            if let Some(which) = native {
                let view = TreeView {
                    tree: file.tree,
                    words: file.words,
                    symbols: syms,
                    kinds: &vocabulary.kinds.0,
                    fields: &file.fields.0,
                    source,
                    shown,
                };
                actual = remap_nodes(project_tree_relation(&view, which), &dfs);
                return;
            }
            let kinds = CatalogService.kinds(relation);
            let demand = all_columns(kinds.len());
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &demand, file.fact_words, &mut sink);
            let shape = ryo_replay::rows::validate_fill(
                relation,
                &answer,
                &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
                &sink.columns,
                kinds.len(),
            );
            assert!(shape.is_ok(), "{shown}: {shape:?}");
            let lookup = ryo_language::share(file.fact_words);
            let decoded = decode_columns(&sink, kinds, &lookup, source, shown, unknowns);
            actual = remap_nodes(decoded, &dfs);
        })
        .map_err(|err| format!("walk of {shown} for {relation:?} failed: {err:?}"))?;
    assert!(called, "walk callback did not run for {shown}");
    Ok(actual)
}

/// Lists every `input.*` file inside `folder_dir` in sorted order.
fn fixture_inputs(folder_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(folder_dir)
        .map_err(|err| format!("read {}: {err}", folder_dir.display()))?;
    let mut inputs = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|err| format!("read entry in {}: {err}", folder_dir.display()))?
            .path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("input."))
        {
            inputs.push(path);
        }
    }
    inputs.sort();
    if inputs.is_empty() {
        return Err(format!(
            "no input.* files found in {}",
            folder_dir.display()
        ));
    }
    Ok(inputs)
}

/// Returns the expected `(walk, project)` `Coverage` of every catalog relation for TypeScript.
fn expected_coverage(relation: Relation) -> (Coverage, Coverage) {
    match relation {
        // 35 walk-answered catalog relations.
        Relation::Annotates
        | Relation::Assigns
        | Relation::BindingRead
        | Relation::BindingUse
        | Relation::CallArgument
        | Relation::Comment
        | Relation::CompilerFeature
        | Relation::Decorates
        | Relation::Defines
        | Relation::Directive
        | Relation::ExpressionShape
        | Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::Function
        | Relation::Inherits
        | Relation::NumericLiteral
        | Relation::Parameter
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax
        | Relation::Reference
        | Relation::Resolves
        | Relation::Scope
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SourceLocation
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree
        | Relation::Visibility => (Coverage::Answers, Coverage::Elsewhere),

        // 6 project-answered manifest relations.
        Relation::AnalyzedSource
        | Relation::FilePackage
        | Relation::ManifestDiagnostic
        | Relation::PackageDependency
        | Relation::SourceDependency
        | Relation::WorkspaceMember => (Coverage::Elsewhere, Coverage::Answers),

        // 2 project manifest relations not yet read.
        Relation::ModuleIdentity | Relation::ProjectNamespaceMembership => (
            Coverage::Elsewhere,
            Coverage::Absent(AbsenceCause::NotYetRead),
        ),

        // 5 engine filesystem relations.
        Relation::FilesystemExecutable
        | Relation::FilesystemFile
        | Relation::FilesystemLine
        | Relation::FilesystemLineCount
        | Relation::FilesystemReadFailure => (Coverage::Elsewhere, Coverage::Elsewhere),

        // Absent because TypeScript has no such construct / document kind.
        Relation::AnnotationEvaluation | Relation::AttributePath => (
            Coverage::Absent(AbsenceCause::NoSuchConstruct),
            Coverage::Elsewhere,
        ),
        Relation::Entry | Relation::Mapping | Relation::SequenceElement => (
            Coverage::Absent(AbsenceCause::NotAKeyedDocument),
            Coverage::Elsewhere,
        ),
        Relation::Prose => (
            Coverage::Absent(AbsenceCause::NotADocument),
            Coverage::Elsewhere,
        ),

        // Absent because not yet read by TypeScript.
        Relation::BindingEvent
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::ConstantKey
        | Relation::DocumentLink
        | Relation::EmbeddedExpression
        | Relation::ExpressionType
        | Relation::FormatField
        | Relation::FormatParse
        | Relation::FormatSpecification
        | Relation::FunctionTerminal
        | Relation::Identifier
        | Relation::ImplBlock
        | Relation::ImplicitSymbol
        | Relation::InterpolatedStringLiteral
        | Relation::LanguageTarget
        | Relation::LiteralExpressionParse
        | Relation::LiteralProperties
        | Relation::LookupScope
        | Relation::QualifiedName
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::StandardLibraryImport
        | Relation::TokenLink
        | Relation::TypeBound => (
            Coverage::Absent(AbsenceCause::NotYetRead),
            Coverage::Elsewhere,
        ),
    }
}

/// Verifies `walk.coverage(rel)` and `project.coverage(rel)` for every relation in the catalog.
fn check_catalog_coverage(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
) {
    let walk = linked.walk();
    let project = linked.project();
    for &rel in CatalogService.all() {
        let (want_walk, want_project) = expected_coverage(rel);
        assert_eq!(
            walk.coverage(rel),
            want_walk,
            "walk coverage mismatch for {rel:?}"
        );
        assert_eq!(
            project.coverage(rel),
            want_project,
            "project coverage mismatch for {rel:?}"
        );
    }
}

/// Files, manifests, raw bytes, and per-file notes collected for one manifest fixture.
pub(super) struct CollectedProject {
    /// Sorted repository-relative paths of every file in the fixture.
    files: Vec<String>,
    /// Raw bytes of every file in `files` order.
    file_bytes: Vec<Vec<u8>>,
    /// Every TypeScript/npm/pnpm manifest in the fixture.
    manifests: Vec<ManifestFile>,
    /// Per-file serialized notes in `files` order.
    notes: Vec<Bytes>,
}

/// Recursively collects sorted relative file paths under `dir`.
fn walk_dir_sorted(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|err| format!("read entry in {}: {err}", dir.display()))?
            .path();
        if path.is_dir() {
            walk_dir_sorted(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|err| format!("strip prefix {}: {err}", path.display()))?;
            out.push(rel.to_path_buf());
        } else {
            // Non-file entries (such as symlinks) are skipped in fixture directories.
        }
    }
    Ok(())
}

/// Walks `root` to build the file inventory, manifests, raw bytes, and per-file notes for one
/// manifest fixture.
fn collect_project_fixture(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    root: &Path,
    replay: Option<(&ryo_replay::Capture, &str)>,
) -> Result<CollectedProject, String> {
    let mut rel_paths = Vec::new();
    walk_dir_sorted(root, root, &mut rel_paths)?;
    rel_paths.sort();

    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();

    let mut files = Vec::with_capacity(rel_paths.len());
    let mut file_bytes = Vec::with_capacity(rel_paths.len());
    let mut manifests = Vec::new();
    let mut notes = Vec::with_capacity(rel_paths.len());

    for (idx, stored) in rel_paths.iter().enumerate() {
        let rel_str = stored
            .to_str()
            .ok_or_else(|| format!("non-utf8 path in fixture: {}", stored.display()))?
            .replace('\\', "/");
        let full = root.join(stored);
        let bytes =
            std::fs::read(&full).map_err(|err| format!("read {}: {err}", full.display()))?;
        let rel_str = ryo_replay::rows::manifest_input(replay, rel_str, &bytes)?;
        let rel = Path::new(&rel_str);
        let file_name = rel.file_name().and_then(|name| name.to_str());
        if matches!(
            file_name,
            Some("package.json" | "tsconfig.json" | "pnpm-workspace.yaml")
        ) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            manifests.push(ManifestFile {
                path: FilePath::from(rel_str.clone()),
                text: ManifestText::from(text),
            });
        }
        let mut note = Bytes::default();
        if walk.recognizes(SourcePath::from(rel_str.as_str())) == Recognition::Reads {
            let visit = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_str.as_str()),
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    source: ByteSlice::from(bytes.as_slice()),
                    fields: FieldRequest::Unwanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Unwanted,
            };
            reader
                .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                    note = file.notes.clone();
                })
                .map_err(|err| format!("note walk of {rel_str} failed: {err:?}"))?;
        }
        files.push(rel_str);
        file_bytes.push(bytes);
        notes.push(note);
    }

    Ok(CollectedProject {
        files,
        file_bytes,
        manifests,
        notes,
    })
}

/// Runs `linked.project().project(...)` on a fixture directory and returns decoded rows per relation.
fn run_project_fixture(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    root: &Path,
) -> Result<(CollectedProject, Collect, Symbols), String> {
    let collected = collect_project_fixture(linked, root, None)?;
    let wanted = [
        Relation::AnalyzedSource,
        Relation::SourceDependency,
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::FilePackage,
        Relation::ManifestDiagnostic,
    ];
    let root_path = RootPath::from(root.to_string_lossy().into_owned());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let files: Vec<FilePath> = collected
        .files
        .iter()
        .map(|path| FilePath::from(path.clone()))
        .collect();
    let note_slices: Vec<ByteSlice<'_>> = collected.notes.iter().map(Bytes::as_slice).collect();
    let req = ProjectRequest {
        root: &root_path,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &collected.manifests,
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    let mut symbols = Symbols::default();
    let mut out = Collect::default();
    let _resolved = linked
        .project()
        .project(&req, &mut symbols, &mut out)
        .map_err(|err| format!("project fixture {} failed: {err}", root.display()))?;
    Ok((collected, out, symbols))
}

/// Specification for one expected `PackageDependency` row.
struct PkgDepSpec<'a> {
    /// Source manifest path.
    source: &'a str,
    /// Target manifest path, or empty for external dependencies.
    target: &'a str,
    /// Local dependency alias/binding name.
    binding: &'a str,
    /// Resolved package name.
    package: &'a str,
    /// Dependency kind (`normal`, `dev`, `peer`).
    kind: &'a str,
    /// Whether the dependency is optional.
    optional: bool,
    /// Dependency origin (`registry`, `workspace`, `path`, `git`, `url`).
    origin: &'a str,
    /// Declared requirement string.
    requirement: &'a str,
    /// Whether the requirement pins an exact semver triple.
    exact: bool,
    /// Git revision fragment, if any.
    revision: &'a str,
    /// Catalog reference string, if any.
    catalog: &'a str,
    /// Override/resolution replacement string, if any.
    replacement: &'a str,
}

/// Expected `PackageDependency` specifications for `tests/fixtures/manifests/workspace/`.
const WORKSPACE_PACKAGE_DEPS: &[PkgDepSpec<'static>] = &[
    PkgDepSpec {
        source: "package.json",
        target: "packages/core/package.json",
        binding: "alias",
        package: "core",
        kind: "normal",
        optional: false,
        origin: "registry",
        requirement: "npm:core@1",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "packages/core/package.json",
        binding: "core",
        package: "core",
        kind: "normal",
        optional: false,
        origin: "workspace",
        requirement: "workspace:*",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "packages/core/package.json",
        binding: "core",
        package: "core",
        kind: "dev",
        optional: false,
        origin: "registry",
        requirement: "*",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "packages/core/package.json",
        binding: "core",
        package: "core",
        kind: "peer",
        optional: false,
        origin: "registry",
        requirement: "*",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "packages/util/package.json",
        binding: "util",
        package: "util",
        kind: "normal",
        optional: true,
        origin: "registry",
        requirement: "*",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "",
        binding: "lodash",
        package: "lodash",
        kind: "normal",
        optional: false,
        origin: "registry",
        requirement: "^4.17.21",
        exact: false,
        revision: "",
        catalog: "catalog:",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "",
        binding: "outside",
        package: "outside",
        kind: "normal",
        optional: false,
        origin: "registry",
        requirement: "=4.6.0",
        exact: true,
        revision: "",
        catalog: "",
        replacement: "4.6.1",
    },
    PkgDepSpec {
        source: "package.json",
        target: "",
        binding: "remote",
        package: "remote",
        kind: "normal",
        optional: false,
        origin: "git",
        requirement: "github:owner/remote#v1.2.0",
        exact: false,
        revision: "v1.2.0",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "package.json",
        target: "",
        binding: "tarball",
        package: "tarball",
        kind: "normal",
        optional: false,
        origin: "url",
        requirement: "https://example.com/tarball-1.0.0.tgz",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
    PkgDepSpec {
        source: "packages/util/package.json",
        target: "packages/core/package.json",
        binding: "core",
        package: "core",
        kind: "normal",
        optional: false,
        origin: "path",
        requirement: "",
        exact: false,
        revision: "",
        catalog: "",
        replacement: "",
    },
];

/// Expected `(file, package)` pairs for `tests/fixtures/manifests/workspace/`.
const WORKSPACE_FILE_PACKAGES: &[(&str, &str)] = &[
    ("index.ts", "package.json"),
    ("lib/helper.ts", "package.json"),
    ("package.json", "package.json"),
    ("packages/core/index.ts", "packages/core/package.json"),
    ("packages/core/package.json", "packages/core/package.json"),
    ("packages/core/tsconfig.json", "packages/core/package.json"),
    ("packages/skip/package.json", "packages/skip/package.json"),
    ("packages/util/package.json", "packages/util/package.json"),
    ("packages/util/tsconfig.json", "packages/util/package.json"),
];

/// Expected `PackageDependency` rows for `tests/fixtures/manifests/workspace/`.
fn expected_workspace_package_deps() -> Vec<Vec<Cell>> {
    WORKSPACE_PACKAGE_DEPS.iter().map(pkg_dep_row).collect()
}

/// Builds one `PackageDependency` row in `Vec<Cell>` form.
fn pkg_dep_row(spec: &PkgDepSpec<'_>) -> Vec<Cell> {
    vec![
        Cell::File(spec.source.to_owned()),
        Cell::File(spec.target.to_owned()),
        Cell::Name(spec.binding.to_owned()),
        Cell::Name(spec.package.to_owned()),
        Cell::Name(spec.kind.to_owned()),
        Cell::Name(String::new()),
        Cell::Flag(spec.optional),
        Cell::Name(spec.origin.to_owned()),
        Cell::Name(spec.requirement.to_owned()),
        Cell::Flag(spec.exact),
        Cell::Name(String::new()),
        Cell::Name(String::new()),
        Cell::Name(spec.revision.to_owned()),
        Cell::Name(String::new()),
        Cell::Name(spec.catalog.to_owned()),
        Cell::Name(spec.replacement.to_owned()),
    ]
}

/// Asserts that `actual` equals `expected` (after sorting `expected`).
fn assert_rows_eq(label: &str, actual: &[Vec<Cell>], mut expected: Vec<Vec<Cell>>) {
    expected.sort();
    assert_eq!(actual, expected.as_slice(), "row mismatch for {label}");
}

/// Verifies `tests/fixtures/manifests/workspace/` cell-for-cell across all 6 manifest relations.
fn check_workspace_manifest_fixture(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
) -> Result<(), String> {
    let root = fixtures_root.join("manifests/workspace");
    let (collected, out, symbols) = run_project_fixture(linked, &root)?;
    let files: Vec<&str> = collected.files.iter().map(String::as_str).collect();
    let decode = |rel: Relation| {
        decoded_collected_with_bytes(&out, &symbols, &files, &collected.file_bytes, "", rel)
    };

    assert_rows_eq(
        "workspace::AnalyzedSource",
        &decode(Relation::AnalyzedSource),
        vec![
            vec![Cell::File("index.ts".to_owned())],
            vec![Cell::File("lib/helper.ts".to_owned())],
            vec![Cell::File("packages/core/index.ts".to_owned())],
        ],
    );
    assert_rows_eq(
        "workspace::SourceDependency",
        &decode(Relation::SourceDependency),
        vec![
            vec![
                Cell::File("index.ts".to_owned()),
                Cell::File("packages/core/index.ts".to_owned()),
                Cell::Span(
                    Point { line: 1, column: 1 },
                    Point {
                        line: 1,
                        column: 47,
                    },
                ),
                Cell::Name("import{value}from'./packages/core/index';".to_owned()),
            ],
            vec![
                Cell::File("index.ts".to_owned()),
                Cell::File("lib/helper.ts".to_owned()),
                Cell::Span(
                    Point { line: 2, column: 1 },
                    Point {
                        line: 2,
                        column: 42,
                    },
                ),
                Cell::Name("import{helper}from'./lib/helper.js';".to_owned()),
            ],
        ],
    );
    assert_rows_eq(
        "workspace::PackageDependency",
        &decode(Relation::PackageDependency),
        expected_workspace_package_deps(),
    );
    assert_rows_eq(
        "workspace::WorkspaceMember",
        &decode(Relation::WorkspaceMember),
        vec![
            vec![
                Cell::File("package.json".to_owned()),
                Cell::File("packages/core/package.json".to_owned()),
            ],
            vec![
                Cell::File("package.json".to_owned()),
                Cell::File("packages/util/package.json".to_owned()),
            ],
        ],
    );
    assert_rows_eq(
        "workspace::FilePackage",
        &decode(Relation::FilePackage),
        WORKSPACE_FILE_PACKAGES
            .iter()
            .map(|(file, package)| {
                vec![
                    Cell::File((*file).to_owned()),
                    Cell::File((*package).to_owned()),
                ]
            })
            .collect(),
    );
    assert_rows_eq(
        "workspace::ManifestDiagnostic",
        &decode(Relation::ManifestDiagnostic),
        Vec::new(),
    );
    Ok(())
}

/// Verifies `tests/fixtures/manifests/invalid-manifest/` emits the exact diagnostic row.
fn check_invalid_manifest_fixture(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
) -> Result<(), String> {
    let root = fixtures_root.join("manifests/invalid-manifest");
    let (collected, out, symbols) = run_project_fixture(linked, &root)?;
    let files: Vec<&str> = collected.files.iter().map(String::as_str).collect();
    let actual = decoded_collected_with_bytes(
        &out,
        &symbols,
        &files,
        &collected.file_bytes,
        "",
        Relation::ManifestDiagnostic,
    );
    assert_rows_eq(
        "invalid-manifest::ManifestDiagnostic",
        &actual,
        vec![vec![
            Cell::File("package.json".to_owned()),
            Cell::Span(Point { line: 1, column: 1 }, Point { line: 1, column: 1 }),
            Cell::Name("file-origin".to_owned()),
            Cell::Name("parse".to_owned()),
            Cell::Name("package.json".to_owned()),
            Cell::Name("unreadable-manifest".to_owned()),
            Cell::Name("EOF while parsing an object at line 1 column 1".to_owned()),
        ]],
    );
    Ok(())
}

/// Walks every recognized source file in `spelled/`, `suite/`, and `corpus/` to verify zero
/// panics, valid trees, and spelled-kind coverage.
fn walk_pinned_directories(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let mut reader = walk.open();
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();
    for subdir in ["spelled", "suite", "corpus"] {
        let dir = fixtures_root.join(subdir);
        if !dir.exists() {
            continue;
        }
        let mut paths = Vec::new();
        walk_dir_sorted(&dir, &dir, &mut paths)?;
        paths.sort();
        for rel in paths {
            let rel_str = rel
                .to_str()
                .ok_or_else(|| format!("non-utf8 path: {}", rel.display()))?
                .replace('\\', "/");
            if walk.recognizes(SourcePath::from(rel_str.as_str())) != Recognition::Reads {
                continue;
            }
            let full = dir.join(&rel);
            let bytes =
                std::fs::read(&full).map_err(|err| format!("read {}: {err}", full.display()))?;
            let visit = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_str.as_str()),
                    file: FileId::from(0_u32),
                    source: ByteSlice::from(bytes.as_slice()),
                    fields: FieldRequest::Wanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            };
            let mut visited = false;
            reader
                .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                    visited = true;
                    assert!(
                        usize::from(file.tree.element_count()) > 0,
                        "{subdir}/{rel_str} must produce non-empty tree"
                    );
                    record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
                })
                .map_err(|err| format!("walk of {subdir}/{rel_str} failed: {err:?}"))?;
            assert!(visited, "callback did not run for {subdir}/{rel_str}");
        }
    }
    Ok(())
}

/// Runs the full TypeScript conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = crate::support::contract::FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
    check_catalog_coverage(&linked);

    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let mut seen_spelled = BTreeSet::new();
    for (relation, folder, expected) in catalog_fixtures() {
        let folder_dir = fixtures_root.join("relations").join(folder);
        let inputs = fixture_inputs(&folder_dir)?;
        let mut combined = Vec::new();
        for input_path in inputs {
            let file_name = input_path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("non-utf8 input name: {}", input_path.display()))?;
            // A byte-exact capture keeps the language-facing source extension.
            let file_name = file_name.strip_suffix(".capture").unwrap_or(file_name);
            let shown = format!("{folder}/{file_name}");
            let bytes = std::fs::read(&input_path)
                .map_err(|err| format!("read {}: {err}", input_path.display()))?;
            let rows = read_relation_file(&linked, relation, &shown, &bytes, &mut seen_spelled)?;
            combined.extend(rows);
        }
        combined.sort();
        assert_eq!(
            combined, expected.rows,
            "conformance row mismatch for relation {relation:?} ({folder})"
        );
    }

    check_workspace_manifest_fixture(&linked, &fixtures_root)?;
    check_invalid_manifest_fixture(&linked, &fixtures_root)?;
    walk_pinned_directories(&linked, &fixtures_root, &mut seen_spelled)?;

    let unreachable = load_unreachable_kinds(&fixtures_root)?;
    verify_spelled_kind_coverage(&linked, &seen_spelled, &unreachable)?;
    let checker = ryo_language::ParseMemoryService::new(
        &*linked,
        ryo_language::FileTreeFactory::new(QuietKit),
        &QuietKit,
    );
    checker
        .check_project_wanted_gate(
            ryo_language::BrokenManifestProbe::Broken {
                path: SourcePath::from("package.json"),
                text: ByteSlice::from(b"{broken".as_slice()),
            },
            ryo_language::PerFileSupport::Unsupported,
        )
        .map_err(|err| format!("typescript project wanted-gate contract failed: {err}"))?;
    checker
        .check_render_capability(
            SourcePath::from("probe.ts"),
            ByteSlice::from(b"const x = 1;\n".as_slice()),
            ryo_language::RenderSupport::Unsupported,
        )
        .map_err(|err| format!("typescript render capability contract failed: {err}"))?;
    Ok(())
}

/// Prepare the same input inventory and walk notes used by the project's conformance cases.
pub(super) fn load_replay_manifest(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    capture: &ryo_replay::Capture,
    folder: &str,
) -> Result<CollectedProject, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(folder);
    collect_project_fixture(linked, &root, Some((capture, folder)))
}

ryo_replay::decoded_manifest_rows!(CollectedProject);
