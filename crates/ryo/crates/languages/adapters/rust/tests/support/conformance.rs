//! Conformance runner for `idiomatic-sh-ryo-rust`:
//! - verifies all 25 catalog relation fixtures + Rust's named `mention` relation against `expected.rs`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - verifies manifest project fixtures (`packages`, `patched`, `invalid-manifest`),
//! - walks every pinned `.rs` file in `tests/fixtures/suite/` and `tests/fixtures/corpus/`.

use super::contract::{
    Cell, EmptyProject, QuietKit, all_columns, decode_columns, decoded_collected, offset_to_point,
};
use super::relations::{catalog_fixtures, mention_expected};
use super::tables_fake::{Collect, ColumnSink};
use ryo_language::{
    AbsenceCause, ByteSlice, Catalog as _, CatalogService, CellKind, Coverage, FieldRequest,
    FileId, FilePath, FileTree, GivenProjectInventory, Integer, LanguageConnection, LanguageNaming,
    ManifestFile, ManifestText, NO_SYMBOL, NameText, NamedRequest, NoteRequest, ObservedEntries,
    Position, ProjectRequest, ProjectSearchScope, Relation, RelationNeeds, Repository, RootPath,
    SourcePath, Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols, TreeRead as _,
    VisitRequest, WalkRequest,
};
use std::path::{Path, PathBuf};

/// Maps every `FileTree` position to its DFS pre-order index (matching `expected.rs` node numbering).
fn dfs_order_map(tree: &FileTree) -> Vec<u32> {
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
                        let mapped = usize::try_from(pos)
                            .ok()
                            .and_then(|idx| dfs_map.get(idx))
                            .copied()
                            .unwrap_or(pos);
                        Cell::Node(mapped)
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
struct TreeView<'a> {
    /// Finished file tree.
    tree: &'a FileTree,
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

/// Native tree relation kind for direct projection from `FileTree`.
#[derive(Clone, Copy)]
enum TreeRelation {
    /// Own syntax tree nodes/tokens.
    SyntaxTree,
    /// Own syntax parent-child edges.
    SyntaxChild,
    /// Full semantic tree (including macro expansions).
    SemanticSyntax,
    /// Full semantic parent-child edges.
    SemanticChild,
}

/// Projects one of the four native tree relations into sorted `Cell` rows.
fn project_tree_relation(relation: TreeRelation, view: &TreeView<'_>) -> Vec<Vec<Cell>> {
    let total = usize::from(view.tree.element_count());
    let own = usize::try_from(u32::from(view.tree.own_end()))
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
            let kind_idx = usize::from(u16::from(view.tree.kind_of(pos)));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(NO_SYMBOL);
            let word_text = if sym == NO_SYMBOL {
                String::new()
            } else {
                match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.source), sym) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = view.tree.span_of(pos);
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
            let parent = view.tree.parent_of(pos);
            if parent == pos {
                continue;
            }
            let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
            if parent_raw >= limit {
                continue;
            }
            let parent_id = view.dfs_map.get(parent_raw).copied().unwrap_or_default();
            let child_id = view.dfs_map.get(raw).copied().unwrap_or_default();
            let ordinal = Integer::from(i64::from(u32::from(view.tree.ordinal_of(pos))));
            let field_idx = usize::from(u16::from(view.tree.field_of(pos)));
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
    rows.sort();
    rows
}

/// Walks one fixture file and returns its decoded rows for `relation` using DFS pre-order node ids.
fn read_catalog_fixture(
    linked: &LanguageConnection,
    relation: Relation,
    shown: &str,
    source: &[u8],
) -> Result<Vec<Vec<Cell>>, String> {
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let needs = [relation, Relation::SyntaxTree];
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(shown),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    let mut out = Vec::new();
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, syms| {
            let dfs_map = dfs_order_map(file.tree);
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
            if let Some(native) = tree_rel {
                let view = TreeView {
                    tree: file.tree,
                    words: file.words,
                    symbols: syms,
                    kinds: &vocabulary.kinds.0,
                    fields: &file.fields.0,
                    source,
                    shown,
                    dfs_map: &dfs_map,
                };
                out = project_tree_relation(native, &view);
                return;
            }
            let kinds = CatalogService.kinds(relation);
            let demand = all_columns(kinds.len());
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &demand, file.fact_words, &mut sink);
            assert!(
                !matches!(answer, ryo_language::FactAnswer::Refused(_)),
                "relation {relation:?} unexpectedly refused: {answer:?}"
            );
            let lookup = ryo_language::share(file.fact_words);
            let decoded = decode_columns(&sink, kinds, &lookup, source, shown, unknowns);
            out = remap_nodes(decoded, &dfs_map);
        })
        .map_err(|err| format!("walk of {shown} for {relation:?} failed: {err:?}"))?;
    Ok(out)
}

/// Walks `relations/mention/input.rs` and decodes Rust's named `mention` relation rows.
fn read_mention_fixture(
    linked: &LanguageConnection,
    shown: &str,
    source: &[u8],
) -> Result<Vec<Vec<Cell>>, String> {
    let walk = linked.walk();
    let unknowns = walk.unknown_reasons();
    let decls = walk.named_declarations();
    assert_eq!(decls.len(), 1, "rust declares exactly one named relation");
    let mention_decl = decls
        .first()
        .ok_or_else(|| "rust named_declarations must contain mention".to_owned())?;
    assert_eq!(
        <&str>::from(mention_decl.name),
        "mention",
        "rust named declaration must be named mention"
    );
    let col_kinds: Vec<CellKind> = mention_decl.columns.iter().map(|col| col.kind).collect();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let named = [mention_decl];
    let walk_req = WalkRequest {
        path: SourcePath::from(shown),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        needs: RelationNeeds(&[]),
        named: &named,
        project: &project,
    };
    let mut out = Vec::new();
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, syms| {
            let dfs_map = dfs_order_map(file.tree);
            let mut sink = ColumnSink::default();
            let req = NamedRequest {
                tree: file.tree,
                relations: &named,
                request: walk_req,
                project: &project,
                words: file.named_words,
                symbols: syms,
            };
            let answers = file.facts.named(req, &mut [&mut sink]);
            assert_eq!(answers.len(), 1, "expected one named answer for mention");
            let lookup = ryo_language::share(file.named_words);
            let decoded = decode_columns(&sink, &col_kinds, &lookup, source, shown, unknowns);
            out = remap_nodes(decoded, &dfs_map);
        })
        .map_err(|err| format!("walk of {shown} for mention failed: {err:?}"))?;
    Ok(out)
}

/// Checks coverage verdicts across the entire catalog for Rust's walk and project engines.
fn check_catalog_coverage(linked: &LanguageConnection, covered: &[Relation]) -> Result<(), String> {
    let walk = linked.walk();
    let project = linked.project();
    for &relation in CatalogService.all() {
        let walk_cov = walk.coverage(relation);
        let proj_cov = project.coverage(relation);
        if covered.contains(&relation) {
            assert_eq!(
                walk_cov,
                Coverage::Answers,
                "expected walk coverage Answers for {relation:?}"
            );
        } else {
            let valid = matches!(
                (walk_cov, proj_cov),
                (
                    Coverage::Elsewhere,
                    Coverage::Answers | Coverage::Absent(_) | Coverage::Elsewhere
                ) | (
                    Coverage::Absent(
                        AbsenceCause::NoSuchConstruct
                            | AbsenceCause::NotAKeyedDocument
                            | AbsenceCause::NotADocument
                            | AbsenceCause::NotYetRead,
                    ),
                    Coverage::Elsewhere,
                )
            );
            if !valid {
                return Err(format!(
                    "unexpected coverage pair for {relation:?}: ({walk_cov:?}, {proj_cov:?})"
                ));
            }
        }
    }
    Ok(())
}

/// Collects all files beneath `dir` relative to `base` in sorted order.
fn collect_files(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry in {}: {err}", dir.display()))?;
        paths.push(item.path());
    }
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(base, &path, out)?;
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push(rel.to_path_buf());
        } else {
            // Skip paths outside base.
        }
    }
    Ok(())
}

/// Runs manifest project fixtures (`packages`, `patched`, `invalid-manifest`) through `linked.project()`.
fn check_manifest_fixtures(
    linked: &LanguageConnection,
    fixtures_root: &Path,
) -> Result<(), String> {
    let manifests_root = fixtures_root.join("manifests");
    for (case_name, expect_refused, expect_deps, expect_members) in [
        ("packages", false, 6_usize, 3_usize),
        ("patched", false, 1_usize, 2_usize),
        ("invalid-manifest", true, 0_usize, 0_usize),
    ] {
        let root = manifests_root.join(case_name);
        let mut rels = Vec::new();
        collect_files(&root, &root, &mut rels)?;
        let mut files = Vec::new();
        let mut manifests = Vec::new();
        for rel in &rels {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            files.push(FilePath::from(rel_str.clone()));
            if rel.file_name().and_then(|name| name.to_str()) == Some("Cargo.toml") {
                let text = std::fs::read_to_string(root.join(rel))
                    .map_err(|err| format!("read manifest {rel_str}: {err}"))?;
                manifests.push(ManifestFile {
                    path: FilePath::from(rel_str),
                    text: ManifestText::from(text),
                });
            }
        }
        let req = ProjectRequest {
            root: RootPath::from(root.to_string_lossy().into_owned()),
            repository: Repository::Disk,
            search_scope: ProjectSearchScope::default(),
            given_inventory: GivenProjectInventory::default(),
            observed_entries: ObservedEntries::default(),
            manifests,
            files: files.clone(),
            notes: vec![ryo_language::Bytes::default(); files.len()],
            wanted: vec![
                Relation::PackageDependency,
                Relation::WorkspaceMember,
                Relation::FilePackage,
            ],
        };
        let mut symbols = Symbols::default();
        let mut out = Collect::default();
        let resolved = linked
            .project()
            .project(&req, &mut symbols, &mut out)
            .map_err(|err| format!("manifest fixture {case_name} failed: {err}"))?;
        let file_strs: Vec<&str> = files.iter().map(AsRef::<str>::as_ref).collect();
        let deps = decoded_collected(&out, &symbols, &file_strs, "", Relation::PackageDependency);
        let members = decoded_collected(&out, &symbols, &file_strs, "", Relation::WorkspaceMember);
        assert_eq!(
            !resolved.refused.is_empty(),
            expect_refused,
            "manifest fixture {case_name}: unexpected refused state: {:?}",
            resolved.refused
        );
        assert_eq!(
            deps.len(),
            expect_deps,
            "manifest fixture {case_name}: package_dependency rows mismatch: {deps:?}"
        );
        assert_eq!(
            members.len(),
            expect_members,
            "manifest fixture {case_name}: workspace_member rows mismatch: {members:?}"
        );
    }
    Ok(())
}

/// Walks every `.rs` file in `suite/` and `corpus/` to verify zero panics and valid trees.
fn check_suite_and_corpus(linked: &LanguageConnection, fixtures_root: &Path) -> Result<(), String> {
    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let mut walked_count = 0_usize;
    for dir_name in ["suite", "corpus"] {
        let dir = fixtures_root.join(dir_name);
        let mut files = Vec::new();
        collect_files(&dir, &dir, &mut files)?;
        for rel in files {
            if rel.extension().and_then(|ext| ext.to_str()) != Some("rs") {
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
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    fields: FieldRequest::Unwanted,
                },
                needs: RelationNeeds(&[]),
                named: &[],
                project: &project,
            };
            reader
                .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                    assert!(
                        usize::from(file.tree.element_count()) > 0,
                        "{shown} produced an empty FileTree"
                    );
                })
                .map_err(|err| format!("walk of {shown} failed: {err:?}"))?;
            walked_count += 1;
        }
    }
    assert!(
        walked_count >= 400,
        "expected >= 400 suite+corpus Rust files, walked {walked_count}"
    );
    Ok(())
}

/// Runs the full Rust conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked =
        ryo_rust::linked(QuietKit).map_err(|err| format!("ryo_rust::linked failed: {err}"))?;
    assert_eq!(
        linked.name().as_ref(),
        "rust",
        "linked language must be rust"
    );
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let fixtures = catalog_fixtures();
    assert_eq!(
        fixtures.len(),
        25,
        "rust must check all 25 catalog fixtures"
    );
    let mut covered = Vec::with_capacity(fixtures.len());
    for fixture in &fixtures {
        covered.push(fixture.relation);
        let folder = fixture.expected.relation;
        let shown = format!("{folder}/input.rs");
        let input_path = fixtures_root
            .join("relations")
            .join(folder)
            .join("input.rs");
        let bytes = std::fs::read(&input_path)
            .map_err(|err| format!("read {}: {err}", input_path.display()))?;
        let actual = read_catalog_fixture(&linked, fixture.relation, &shown, &bytes)?;
        assert_eq!(
            actual, fixture.expected.rows,
            "conformance mismatch for catalog relation {:?} ({shown})",
            fixture.relation
        );
    }
    let mention_exp = mention_expected();
    let mention_input = fixtures_root.join("relations/mention/input.rs");
    let mention_bytes = std::fs::read(&mention_input)
        .map_err(|err| format!("read {}: {err}", mention_input.display()))?;
    let mention_actual = read_mention_fixture(&linked, "mention/input.rs", &mention_bytes)?;
    assert_eq!(
        mention_actual, mention_exp.rows,
        "conformance mismatch for named relation `mention`"
    );
    check_catalog_coverage(&linked, &covered)?;
    check_manifest_fixtures(&linked, &fixtures_root)?;
    check_suite_and_corpus(&linked, &fixtures_root)?;
    Ok(())
}
