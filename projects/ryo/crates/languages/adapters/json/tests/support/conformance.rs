//! Conformance runner for `idiomatic-sh-ryo-json`:
//! - verifies all 11 catalog relation fixtures against `expected.rs`,
//! - verifies exact `(walk, project)` coverage of every catalog relation,
//! - verifies every `y_` file in `tests/fixtures/suite/valid/` is accepted cleanly,
//! - verifies every `n_` file in `tests/fixtures/suite/invalid/` is rejected/incomplete,
//! - walks every pinned file in `tests/fixtures/corpus/` cleanly,
//! - verifies every spelled JSON token/extra kind is observed with text.

use super::contract::{
    Cell, QuietKit, Reading, all_columns, decode_columns, offset_to_point, record_spelled_kinds,
    verify_all_spelled_kinds_seen,
};
use super::relations::catalog_fixtures;
use super::tables_fake::ColumnSink;
use ryo_language::{
    AbsenceCause, ByteSlice, Catalog as _, CatalogService, Coverage, FieldRequest, FileColumns,
    FileId, Integer, LanguageNaming, NameText, NoteRequest, Position, Relation, SourcePath, Symbol,
    SymbolTable as _, SymbolTableService, SymbolText, Symbols, SyntaxAcceptance,
    SyntaxCompleteness, VisitRequest, WalkRequest, WordRequest,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Maps every `FileColumns` position to its DFS pre-order index (matching `expected.rs` node numbering).
fn dfs_order_map(tree: &FileColumns) -> Vec<u32> {
    let total = usize::from(ryo_language::FileSummary::from(tree).elements);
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
        for &child in ryo_language::Element::from((tree, pos))
            .children
            .iter()
            .rev()
        {
            stack.push(child);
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
    let total = usize::from(ryo_language::FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(
        ryo_language::FileSummary::from(view.tree).own_end,
    ))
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
            let kind_idx = usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).kind,
            ));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
            let word_text = if sym == Symbol::NO_SYMBOL {
                String::new()
            } else {
                match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.source), sym) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = ryo_language::Element::from((view.tree, pos)).span;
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
            let parent = ryo_language::Element::from((view.tree, pos)).parent;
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
                ryo_language::Element::from((view.tree, pos)).ordinal,
            )));
            let field_idx = usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).field,
            ));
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

/// Walks one fixture file and returns its decoded rows for `relation` using DFS pre-order node ids,
/// recording every spelled token/extra kind seen into `seen_spelled`.
pub(super) fn read_catalog_fixture(
    linked: &crate::support::contract::FixtureLanguage,
    relation: Relation,
    shown: &str,
    source: &[u8],
    seen_spelled: &mut BTreeSet<String>,
) -> Result<Reading, String> {
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let unknowns = walk.unknown_reasons();
    let mut reader = walk.open();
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
    let mut out = None;
    reader
        .visit(visit, &mut symbols, &mut |file, syms| {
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
                out = Some(Reading {
                    rows: project_tree_relation(native, &view),
                    answer: None,
                });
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
            let lookup = &*file.fact_words;
            let decoded = decode_columns(&sink, kinds, lookup, source, shown, unknowns);
            out = Some(Reading {
                rows: remap_nodes(decoded, &dfs_map),
                answer: Some(answer),
            });
        })
        .map_err(|err| format!("walk of {shown} for {relation:?} failed: {err:?}"))?;
    out.ok_or_else(|| format!("{shown}: no visit for {relation:?}"))
}

/// Exact expected `project` coverage verdict for every catalog relation of JSON.
const fn expected_project_coverage(relation: Relation) -> Coverage {
    if matches!(
        relation,
        Relation::AnalyzedSource
            | Relation::FilePackage
            | Relation::ManifestDiagnostic
            | Relation::PackageDependency
            | Relation::ProjectNamespaceMembership
            | Relation::SourceDependency
            | Relation::WorkspaceMember
    ) {
        Coverage::Absent(AbsenceCause::NoManifests)
    } else if matches!(relation, Relation::ModuleIdentity) {
        Coverage::Absent(AbsenceCause::NotYetRead)
    } else {
        Coverage::Elsewhere
    }
}

/// Exact expected `walk` coverage verdict for every catalog relation of JSON.
const fn expected_walk_coverage(relation: Relation) -> Coverage {
    match relation {
        Relation::Comment
        | Relation::Entry
        | Relation::Mapping
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SequenceElement
        | Relation::SourceLocation
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree => Coverage::Answers,

        Relation::AnalyzedSource
        | Relation::FilePackage
        | Relation::FilesystemExecutable
        | Relation::FilesystemFile
        | Relation::FilesystemLine
        | Relation::FilesystemLineCount
        | Relation::FilesystemReadFailure
        | Relation::ManifestDiagnostic
        | Relation::ModuleIdentity
        | Relation::PackageDependency
        | Relation::ProjectNamespaceMembership
        | Relation::SourceDependency
        | Relation::WorkspaceMember => Coverage::Elsewhere,

        Relation::Annotates
        | Relation::Assigns
        | Relation::AttributePath
        | Relation::CallArgument
        | Relation::Decorates
        | Relation::Defines
        | Relation::Function
        | Relation::Identifier
        | Relation::Inherits
        | Relation::Parameter
        | Relation::QualifiedName
        | Relation::Reference
        | Relation::Resolves
        | Relation::Scope
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::Visibility => Coverage::Absent(AbsenceCause::NotCode),

        Relation::Directive => Coverage::Absent(AbsenceCause::NoSuchConstruct),
        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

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
        | Relation::ExpressionShape
        | Relation::ExpressionType
        | Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::FormatField
        | Relation::FormatParse
        | Relation::FormatSpecification
        | Relation::FunctionTerminal
        | Relation::ImplBlock
        | Relation::ImplicitSymbol
        | Relation::InterpolatedStringLiteral
        | Relation::LanguageTarget
        | Relation::LiteralExpressionParse
        | Relation::LiteralProperties
        | Relation::LookupScope
        | Relation::NumericLiteral
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::StandardLibraryImport
        | Relation::TokenLink
        | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
    }
}

/// Exact expected `(walk, project)` coverage pair for every catalog relation of JSON.
const fn expected_coverage(relation: Relation) -> (Coverage, Coverage) {
    (
        expected_walk_coverage(relation),
        expected_project_coverage(relation),
    )
}

/// Checks exact `(walk, project)` coverage verdicts across the entire catalog for JSON.
fn check_catalog_coverage(
    linked: &crate::support::contract::FixtureLanguage,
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
        answered, 11,
        "json walk must answer exactly 11 catalog relations"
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

/// Walks a directory of suite or corpus files, asserting `expected_acceptance` on each matching file.
fn check_fixture_group(
    linked: &crate::support::contract::FixtureLanguage,
    fixtures_root: &Path,
    subdir: &str,
    expected_acceptance: SyntaxAcceptance,
    expected_count: usize,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    let walk = linked.walk();
    let vocabulary = walk.vocabulary();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

    let mut files = Vec::new();
    collect_files(fixtures_root, &fixtures_root.join(subdir), &mut files)?;
    let mut checked = 0_usize;
    for rel in &files {
        let shown = rel.to_string_lossy();
        if !shown.ends_with(".json") && !shown.ends_with(".jsonc") {
            continue;
        }
        let bytes =
            std::fs::read(fixtures_root.join(rel)).map_err(|err| format!("read {shown}: {err}"))?;
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown.as_ref()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes.as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        reader
            .visit(visit, &mut symbols, &mut |file, _syms| {
                record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
                assert_eq!(
                    ryo_language::FileSummary::from(file.tree).acceptance,
                    expected_acceptance,
                    "unexpected acceptance verdict for {shown}"
                );
                if expected_acceptance == SyntaxAcceptance::Accepted {
                    assert_eq!(
                        file.completeness.syntax,
                        SyntaxCompleteness::Complete,
                        "accepted file {shown} must be syntax-complete"
                    );
                    assert_eq!(
                        usize::from(ryo_language::FileSummary::from(file.tree).errors),
                        0,
                        "accepted file {shown} must have 0 syntax errors"
                    );
                } else {
                    assert!(
                        usize::from(ryo_language::FileSummary::from(file.tree).errors) > 0,
                        "rejected file {shown} must report at least one syntax error"
                    );
                }
            })
            .map_err(|err| format!("walk of {shown} failed: {err:?}"))?;
        checked += 1;
    }
    assert_eq!(
        checked, expected_count,
        "expected exactly {expected_count} JSON/JSONC files under {subdir}"
    );
    Ok(())
}

/// Walks every `y_` valid file and `n_` invalid file in `JSONTestSuite` plus all corpus files.
fn check_suite_and_corpus(
    linked: &crate::support::contract::FixtureLanguage,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<(), String> {
    check_fixture_group(
        linked,
        fixtures_root,
        "suite/valid",
        SyntaxAcceptance::Accepted,
        95,
        seen_spelled,
    )?;
    check_fixture_group(
        linked,
        fixtures_root,
        "suite/invalid",
        SyntaxAcceptance::Rejected,
        188,
        seen_spelled,
    )?;
    check_fixture_group(
        linked,
        fixtures_root,
        "corpus",
        SyntaxAcceptance::Accepted,
        9,
        seen_spelled,
    )?;
    Ok(())
}

/// Runs the complete JSON conformance check suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = crate::support::contract::FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let relations_root = fixtures_root.join("relations");

    let fixtures = catalog_fixtures();
    let covered: Vec<Relation> = fixtures.iter().map(|item| item.relation).collect();
    check_catalog_coverage(&linked, &covered);

    let mut seen_spelled = BTreeSet::new();
    for item in &fixtures {
        let folder = item.expected.relation;
        let shown = format!("{folder}/{}", item.input_name);
        let input_path = relations_root.join(&shown);
        let source = std::fs::read(&input_path)
            .map_err(|err| format!("read fixture {}: {err}", input_path.display()))?;
        let actual =
            read_catalog_fixture(&linked, item.relation, &shown, &source, &mut seen_spelled)?;
        assert_eq!(
            actual, item.expected.reading,
            "conformance reading mismatch for relation {:?} ({shown})",
            item.relation
        );
    }

    check_suite_and_corpus(&linked, &fixtures_root, &mut seen_spelled)?;
    verify_all_spelled_kinds_seen(&linked, &seen_spelled)?;
    ryo_language::check_project_wanted_gate(
        &linked,
        ryo_language::BrokenManifestProbe::None,
        ryo_language::PerFileSupport::Unsupported,
    )
    .map_err(|err| format!("json project wanted-gate contract failed: {err}"))?;
    ryo_language::check_render_capability(
        &linked,
        SourcePath::from("probe.json"),
        ByteSlice::from(b"{\"a\": 1}".as_slice()),
        ryo_language::RenderSupport::Unsupported,
    )
    .map_err(|err| format!("json render capability contract failed: {err}"))?;
    Ok(())
}
