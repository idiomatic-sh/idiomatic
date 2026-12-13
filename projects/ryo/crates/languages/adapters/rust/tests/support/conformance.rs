//! Conformance runner for `idiomatic-sh-ryo-rust`:
//! - verifies all 25 catalog relation fixtures + Rust's named `mention` relation against `expected.rs`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - verifies manifest project fixtures (`packages`, `patched`, `invalid-manifest`),
//! - walks every pinned `.rs` file in `tests/fixtures/suite/` and `tests/fixtures/corpus/`.

use super::contract::{
    Cell, Point, QuietKit, all_columns, decode_columns, decoded_collected_with_bytes,
    load_unreachable_kinds, offset_to_point, record_spelled_kinds, verify_spelled_kind_coverage,
};
use super::relations::{catalog_fixtures, mention_expected};
use super::tables_fake::{Collect, ColumnSink};
use ryo_language::Connected as _;
use ryo_language::ParseMemory as _;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Catalog as _, CatalogService, CellKind, Coverage, FieldRequest,
    FileId, FilePath, FileTree, GivenProjectInventory, Integer, LanguageNaming, ManifestFile,
    ManifestText, NO_SYMBOL, NameText, NamedRequest, NoteRequest, ObservedEntries, Position,
    ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath, SourcePath, Symbol,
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
                        // Synthetic diagnostic node IDs carry bit 31 (`0x8000_0000`); all real
                        // tree element positions must map through `dfs_map`.
                        if pos & 0x8000_0000 != 0 {
                            Cell::Node(pos)
                        } else {
                            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
                            assert!(
                                idx < dfs_map.len(),
                                "unmapped node position {pos} (tree has {} elements)",
                                dfs_map.len()
                            );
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
fn project_tree_relation(
    relation: TreeRelation,
    view: &TreeView<'_, impl ryo_language::Instruments>,
) -> Vec<Vec<Cell>> {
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

/// Verifies the requested outcome and rectangular columnar answer before decoding any cell.
pub(crate) fn validate_fill(
    relation: Relation,
    answer: &ryo_language::FactAnswer,
    sink: &ColumnSink,
    width: usize,
) -> Result<(), String> {
    ryo_replay::rows::validate_fill(
        relation,
        answer,
        &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
        &sink.columns,
        width,
    )
    .map_err(|err| err.to_string())
}

/// Walks one fixture file and returns its decoded rows for `relation` using DFS pre-order node ids,
/// recording every spelled token kind seen into `seen_spelled`.
pub(crate) fn read_catalog_fixture(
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
    let mut out = Err(format!("{relation:?}: fixture was never visited"));
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, syms| {
            record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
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
                out = Ok(project_tree_relation(native, &view));
                return;
            }
            let kinds = CatalogService.kinds(relation);
            let demand = all_columns(kinds.len());
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &demand, file.fact_words, &mut sink);
            out = validate_fill(relation, &answer, &sink, kinds.len()).map(|()| {
                let lookup = ryo_language::share(file.fact_words);
                let decoded = decode_columns(&sink, kinds, &lookup, source, shown, unknowns);
                remap_nodes(decoded, &dfs_map)
            });
        })
        .map_err(|err| format!("walk of {shown} for {relation:?} failed: {err:?}"))?;
    out
}

/// Walks `relations/mention/input.rs` and decodes Rust's named `mention` relation rows.
pub(super) fn read_mention_fixture(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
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
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();
    let named = [mention_decl];
    let walk_req = WalkRequest {
        path: SourcePath::from(shown),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut out = Vec::new();
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            let dfs_map = dfs_order_map(file.tree);
            let mut sink = ColumnSink::default();
            let req = NamedRequest {
                relations: &named,
                words: file.named_words,
            };
            let answers = file.facts.named(req, &mut [&mut sink]);
            assert!(
                matches!(answers.as_slice(), [Ok(ryo_language::FileRows::Complete)]),
                "expected a complete mention fill, got {answers:?}"
            );
            let lookup = ryo_language::share(file.named_words);
            let decoded = decode_columns(&sink, &col_kinds, &lookup, source, shown, unknowns);
            out = remap_nodes(decoded, &dfs_map);
        })
        .map_err(|err| format!("walk of {shown} for mention failed: {err:?}"))?;
    Ok(out)
}

/// Exact expected `(walk, project)` coverage pair for every catalog relation of Rust.
const fn expected_coverage(relation: Relation) -> (Coverage, Coverage) {
    match relation {
        // 25 walk-answered syntax relations.
        Relation::Annotates
        | Relation::Assigns
        | Relation::AttributePath
        | Relation::CallArgument
        | Relation::Comment
        | Relation::Decorates
        | Relation::Defines
        | Relation::ExpressionShape
        | Relation::Function
        | Relation::Inherits
        | Relation::NumericLiteral
        | Relation::Parameter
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

        // Walk relations absent by language construct / document kind.
        Relation::Directive => (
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

        // Walk relations not yet read.
        Relation::AnnotationEvaluation
        | Relation::BindingEvent
        | Relation::BindingRead
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BindingUse
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::CompilerFeature
        | Relation::ConstantKey
        | Relation::DocumentLink
        | Relation::EmbeddedExpression
        | Relation::ExpressionType
        | Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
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
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax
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

/// Checks exact `(walk, project)` coverage verdicts across the entire catalog for Rust.
fn check_catalog_coverage(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    covered: &[Relation],
) {
    let walk = linked.walk();
    let project = linked.project();
    let mut answered = 0_usize;
    for &relation in CatalogService.all() {
        let got = (walk.coverage(relation), project.coverage(relation));
        let want = expected_coverage(relation);
        assert_eq!(
            got, want,
            "exact coverage mismatch for {relation:?}: got {got:?}, expected {want:?}"
        );
        if got.0 == Coverage::Answers {
            answered += 1;
            assert!(
                covered.contains(&relation),
                "walk-answered relation {relation:?} has no conformance fixture"
            );
        } else {
            assert!(
                !covered.contains(&relation),
                "non-answered relation {relation:?} unexpectedly in covered list"
            );
        }
    }
    assert_eq!(
        answered, 25,
        "rust walk must answer exactly 25 catalog relations"
    );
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

/// Shorthand constructors for manifest fixture expected cells.
fn m_file(path: &str) -> Cell {
    Cell::File(path.to_owned())
}

/// Shorthand constructor for an expected `Cell::Name`.
fn m_name(text: &str) -> Cell {
    Cell::Name(text.to_owned())
}

/// Shorthand constructor for an expected `Cell::Span`.
const fn m_span(start: (u32, u32), end: (u32, u32)) -> Cell {
    Cell::Span(
        Point {
            line: start.0,
            column: start.1,
        },
        Point {
            line: end.0,
            column: end.1,
        },
    )
}

/// Expected decoded rows across all 6 manifest relations for a manifest fixture case.
struct ManifestCaseExpectation {
    /// Fixture directory name under `tests/fixtures/manifests/`.
    name: &'static str,
    /// Whether `resolved.refused` must be non-empty.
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

/// Builds one expected `PackageDependency` row from its `(from, to)`, text fields, and flags.
fn dep_row(
    files: (&str, &str),
    identity: (&str, &str, &str, &str),
    optional: bool,
    source: (&str, &str),
    exact: bool,
    git_and_meta: (&str, &str, &str, &str, &str, &str),
) -> Vec<Cell> {
    vec![
        m_file(files.0),
        m_file(files.1),
        m_name(identity.0),
        m_name(identity.1),
        m_name(identity.2),
        m_name(identity.3),
        Cell::Flag(optional),
        m_name(source.0),
        m_name(source.1),
        Cell::Flag(exact),
        m_name(git_and_meta.0),
        m_name(git_and_meta.1),
        m_name(git_and_meta.2),
        m_name(git_and_meta.3),
        m_name(git_and_meta.4),
        m_name(git_and_meta.5),
    ]
}

/// Expected `PackageDependency` rows for the `packages` manifest fixture.
fn packages_deps_expectation() -> Vec<Vec<Cell>> {
    let mut deps = vec![
        dep_row(
            ("app/Cargo.toml", ""),
            ("followed", "followed", "normal", ""),
            false,
            ("git", ""),
            false,
            ("main", "", "", "", "", ""),
        ),
        dep_row(
            ("app/Cargo.toml", ""),
            ("shared", "shared", "normal", ""),
            false,
            ("git", ""),
            false,
            ("", "v1.0.0", "", "", "workspace = true", ""),
        ),
        dep_row(
            ("app/Cargo.toml", "support/Cargo.toml"),
            ("helper", "support", "normal", ""),
            true,
            ("path", "0.1"),
            false,
            ("", "", "", "", "", ""),
        ),
        dep_row(
            ("app/Cargo.toml", ""),
            ("remote", "remote", "normal", ""),
            false,
            ("git", ""),
            false,
            ("", "", "0123456", "", "", ""),
        ),
        dep_row(
            ("app/Cargo.toml", "tool/Cargo.toml"),
            ("tool", "tool", "build", "cfg(unix)"),
            false,
            ("path", ""),
            false,
            ("", "", "", "", "", ""),
        ),
        dep_row(
            ("app/Cargo.toml", "tool/Cargo.toml"),
            ("tool", "tool", "dev", ""),
            false,
            ("path", "=0.1.0"),
            true,
            ("", "", "", "", "", ""),
        ),
    ];
    deps.sort();
    deps
}

/// Expected tables for the `packages` manifest fixture.
fn packages_expectation() -> ManifestCaseExpectation {
    let deps = packages_deps_expectation();

    let mut members = vec![
        vec![m_file("Cargo.toml"), m_file("app/Cargo.toml")],
        vec![m_file("Cargo.toml"), m_file("support/Cargo.toml")],
        vec![m_file("Cargo.toml"), m_file("tool/Cargo.toml")],
    ];
    members.sort();

    let mut file_packages = vec![
        vec![m_file("Cargo.toml"), m_file("Cargo.toml")],
        vec![m_file("app/Cargo.toml"), m_file("app/Cargo.toml")],
        vec![m_file("app/src/lib.rs"), m_file("app/Cargo.toml")],
        vec![m_file("app/src/util.rs"), m_file("app/Cargo.toml")],
        vec![m_file("app/tests/smoke.rs"), m_file("app/Cargo.toml")],
        vec![m_file("support/Cargo.toml"), m_file("support/Cargo.toml")],
        vec![m_file("support/src/lib.rs"), m_file("support/Cargo.toml")],
        vec![m_file("tool/Cargo.toml"), m_file("tool/Cargo.toml")],
        vec![m_file("tool/src/lib.rs"), m_file("tool/Cargo.toml")],
    ];
    file_packages.sort();

    let mut source_deps = vec![
        vec![
            m_file("app/src/lib.rs"),
            m_file("app/src/util.rs"),
            m_span((4, 5), (4, 17)),
            m_name("util::double"),
        ],
        vec![
            m_file("app/src/lib.rs"),
            m_file("app/src/util.rs"),
            m_span((12, 9), (12, 30)),
            m_name("crate::utilashelper"),
        ],
        vec![
            m_file("app/src/lib.rs"),
            m_file("app/src/util.rs"),
            m_span((13, 29), (13, 43)),
            m_name("helper::double"),
        ],
        vec![
            m_file("app/src/lib.rs"),
            m_file("support/src/lib.rs"),
            m_span((7, 17), (7, 30)),
            m_name("helper::ready"),
        ],
        vec![
            m_file("app/src/lib.rs"),
            m_file("tool/src/lib.rs"),
            m_span((23, 21), (23, 32)),
            m_name("tool::ready"),
        ],
        vec![
            m_file("app/tests/smoke.rs"),
            m_file("tool/src/lib.rs"),
            m_span((1, 17), (1, 28)),
            m_name("tool::ready"),
        ],
    ];
    source_deps.sort();

    let mut analyzed = vec![
        vec![m_file("app/src/lib.rs")],
        vec![m_file("app/src/util.rs")],
        vec![m_file("app/tests/smoke.rs")],
        vec![m_file("support/src/lib.rs")],
        vec![m_file("tool/src/lib.rs")],
    ];
    analyzed.sort();

    ManifestCaseExpectation {
        name: "packages",
        expect_refused: false,
        deps,
        members,
        file_packages,
        source_deps,
        analyzed,
        diagnostics: Vec::new(),
    }
}

/// Expected tables for the `patched` manifest fixture.
fn patched_expectation() -> ManifestCaseExpectation {
    let deps = vec![dep_row(
        ("app/Cargo.toml", "y/Cargo.toml"),
        ("y", "y", "normal", ""),
        false,
        ("registry", "0.1"),
        false,
        ("", "", "", "", "", "y"),
    )];
    let mut members = vec![
        vec![m_file("Cargo.toml"), m_file("app/Cargo.toml")],
        vec![m_file("Cargo.toml"), m_file("y/Cargo.toml")],
    ];
    members.sort();
    let mut file_packages = vec![
        vec![m_file("Cargo.lock"), m_file("Cargo.toml")],
        vec![m_file("Cargo.toml"), m_file("Cargo.toml")],
        vec![m_file("app/Cargo.toml"), m_file("app/Cargo.toml")],
        vec![m_file("app/src/lib.rs"), m_file("app/Cargo.toml")],
        vec![m_file("y/Cargo.toml"), m_file("y/Cargo.toml")],
        vec![m_file("y/src/lib.rs"), m_file("y/Cargo.toml")],
    ];
    file_packages.sort();
    let mut analyzed = vec![vec![m_file("app/src/lib.rs")], vec![m_file("y/src/lib.rs")]];
    analyzed.sort();
    ManifestCaseExpectation {
        name: "patched",
        expect_refused: false,
        deps,
        members,
        file_packages,
        source_deps: Vec::new(),
        analyzed,
        diagnostics: Vec::new(),
    }
}

/// Expected tables for the `invalid-manifest` fixture.
fn invalid_manifest_expectation() -> ManifestCaseExpectation {
    let diagnostics = vec![vec![
        m_file("Cargo.toml"),
        m_span((1, 1), (1, 1)),
        m_name("file-origin"),
        m_name("parse"),
        m_name("cargo-manifest"),
        m_name("unreadable-manifest"),
        m_name("unclosed table, expected `]`"),
    ]];
    ManifestCaseExpectation {
        name: "invalid-manifest",
        expect_refused: true,
        deps: Vec::new(),
        members: Vec::new(),
        file_packages: Vec::new(),
        source_deps: Vec::new(),
        analyzed: Vec::new(),
        diagnostics,
    }
}

/// Builds the full exact expected tables for `packages`, `patched`, and `invalid-manifest`.
fn manifest_expectations() -> Vec<ManifestCaseExpectation> {
    vec![
        packages_expectation(),
        patched_expectation(),
        invalid_manifest_expectation(),
    ]
}

/// Files, manifests, raw bytes, and `.rs` notes collected for one manifest fixture.
pub(super) struct LoadedManifestCase {
    /// Relative paths for every file in the fixture.
    files: Vec<FilePath>,
    /// Raw file bytes aligned with `files`.
    file_bytes: Vec<Vec<u8>>,
    /// Every `Cargo.toml` manifest in the fixture.
    manifests: Vec<ManifestFile>,
    /// Encoded file notes aligned with `files`.
    notes: Vec<Bytes>,
}

/// Walks `root` to build the file inventory, manifests, raw bytes, and `.rs` notes for one
/// manifest fixture case.
fn load_manifest_case<R>(
    reader: &mut R,
    tree: &mut FileTree<R::Instruments>,
    walk_symbols: &mut Symbols,
    case_name: &str,
    root: &Path,
    replay: Option<(&ryo_replay::Capture, &str)>,
) -> Result<LoadedManifestCase, String>
where
    R: ryo_language::NumberedReader + ?Sized,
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
        if rel.file_name().and_then(|name| name.to_str()) == Some("Cargo.toml") {
            let text = String::from_utf8(raw_bytes.clone())
                .map_err(|err| format!("utf8 manifest {rel_str}: {err}"))?;
            manifests.push(ManifestFile {
                path: FilePath::from(rel_str.clone()),
                text: ManifestText::from(text),
            });
        }
        let mut note = Bytes::default();
        if rel.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            let visit = VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from(rel_str.as_str()),
                    file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    source: ByteSlice::from(raw_bytes.as_slice()),
                    fields: FieldRequest::Unwanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            };
            reader
                .visit(visit, tree, walk_symbols, &mut |file, _syms| {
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

/// Runs manifest project fixtures (`packages`, `patched`, `invalid-manifest`) through
/// `linked.project()`, verifying exact decoded rows for all 6 manifest relations.
fn check_manifest_fixtures(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
) -> Result<(), String> {
    let manifests_root = fixtures_root.join("manifests");
    let mut reader = linked.walk().open();
    let mut tree = linked.tree();
    let mut walk_symbols = Symbols::default();
    for expected in manifest_expectations() {
        let case_name = expected.name;
        let root = manifests_root.join(case_name);
        let loaded = load_manifest_case(
            &mut *reader,
            &mut tree,
            &mut walk_symbols,
            case_name,
            &root,
            None,
        )?;
        let root_path = RootPath::from(root.to_string_lossy().into_owned());
        let search_scope = ProjectSearchScope::default();
        let given_inventory = GivenProjectInventory::default();
        let observed_entries = ObservedEntries::default();
        let note_slices: Vec<ByteSlice<'_>> = loaded.notes.iter().map(Bytes::as_slice).collect();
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
        let mut out = Collect::default();
        let resolved = linked
            .project()
            .project(&req, &mut symbols, &mut out)
            .map_err(|err| format!("manifest fixture {case_name} failed: {err}"))?;
        let file_strs: Vec<&str> = loaded.files.iter().map(AsRef::<str>::as_ref).collect();
        let decode = |rel| {
            decoded_collected_with_bytes(&out, &symbols, &file_strs, &loaded.file_bytes, "", rel)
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

/// Walks every `.rs` file in `spelled/`, `suite/`, and `corpus/` to verify zero panics, valid
/// trees, and spelled-kind coverage.
fn check_suite_and_corpus(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    let vocabulary = linked.walk().vocabulary();
    let mut reader = linked.walk().open();
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();
    let mut walked_count = 0_usize;
    for dir_name in ["allocation", "spelled", "suite", "corpus"] {
        let dir = fixtures_root.join(dir_name);
        let mut files = Vec::new();
        collect_files(&dir, &dir, &mut files)?;
        let record_for_routes_coverage = matches!(dir_name, "allocation" | "spelled");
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
                    fields: FieldRequest::Unwanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            };
            reader
                .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                    assert!(
                        usize::from(file.tree.element_count()) > 0,
                        "{shown} produced an empty FileTree"
                    );
                    if record_for_routes_coverage {
                        record_spelled_kinds(
                            file.tree,
                            file.words,
                            &vocabulary.kinds.0,
                            seen_spelled,
                        );
                    }
                })
                .map_err(|err| format!("walk of {shown} failed: {err:?}"))?;
            walked_count += 1;
        }
    }
    assert!(
        walked_count >= 400,
        "expected >= 400 spelled+suite+corpus Rust files, walked {walked_count}"
    );
    Ok(())
}

/// Runs the full Rust conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = crate::support::contract::FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_rust::linked failed: {err}"))?;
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
    let mut seen_spelled = BTreeSet::new();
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
        let actual =
            read_catalog_fixture(&linked, fixture.relation, &shown, &bytes, &mut seen_spelled)?;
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
    check_catalog_coverage(&linked, &covered);
    check_manifest_fixtures(&linked, &fixtures_root)?;
    check_suite_and_corpus(&linked, &fixtures_root, &mut seen_spelled)?;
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
                path: SourcePath::from("Cargo.toml"),
                text: ByteSlice::from(b"[package\nbroken".as_slice()),
            },
            ryo_language::PerFileSupport::Unsupported,
        )
        .map_err(|err| format!("rust project wanted-gate contract failed: {err}"))?;
    checker
        .check_render_capability(
            SourcePath::from("probe.rs"),
            ByteSlice::from(b"fn main() {}\n".as_slice()),
            ryo_language::RenderSupport::Unsupported,
        )
        .map_err(|err| format!("rust render capability contract failed: {err}"))?;
    Ok(())
}

/// Prepare the same input inventory and walk notes used by the project's conformance cases.
pub(super) fn load_replay_manifest(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    capture: &ryo_replay::Capture,
    folder: &str,
) -> Result<LoadedManifestCase, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/manifests")
        .join(folder);
    load_manifest_case(
        &mut *linked.walk().open(),
        &mut linked.tree(),
        &mut Symbols::default(),
        folder,
        &root,
        Some((capture, folder)),
    )
}

ryo_replay::decoded_manifest_rows!(LoadedManifestCase);
