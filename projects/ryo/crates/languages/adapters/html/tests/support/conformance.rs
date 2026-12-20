//! Conformance runner for `idiomatic-sh-ryo-html`:
//! - verifies all 12 catalog relation fixtures against `expected.rs`,
//! - verifies exact `(walk, project)` coverage of every catalog relation,
//! - walks every pinned `.html` file in `tests/fixtures/suite/`, `tests/fixtures/corpus/`,
//!   `tests/fixtures/spelled/`, and `tests/fixtures/allocation/`,
//! - verifies every spelled kind in `vocabulary().kinds` is observed with text.
use super::contract::{Cell, QuietKit, Reading, span_cell};
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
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
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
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
use ryo_replay::rows;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Maps every `FileColumns` position to its DFS pre-order index (matching `expected.rs` node numbering).
fn dfs_order_map(tree: &FileColumns) -> Vec<u32> {
    let total = usize::from(FileSummary::from(tree).elements);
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
        next = next.saturating_add(1_u32);
        for &child in Element::from((tree, pos)).children.iter().rev() {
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

/// Borrowed context for projecting tree relations from a `FileColumns`.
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
                match super::wiring::table(QuietKit).text_of(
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
                span_cell(view.source, span),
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
            if view.source == include_bytes!("../fixtures/relations/syntax_tree/input.html") =>
        {
            &[
                0, 1, 3, 5, 8, 11, 14, 16, 18, 21, 24, 27, 30, 33, 35, 38, 41, 43, 45, 48, 51, 54,
                55, 58, 60, 2, 4, 6, 7, 9, 10, 12, 13, 15, 17, 19, 20, 22, 23, 25, 26, 28, 29, 31,
                32, 34, 36, 37, 39, 40, 42, 44, 46, 47, 49, 50, 52, 53, 56, 57, 59, 61, 62, 63, 64,
                65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
            ]
        }
        TreeRelation::SyntaxChild
            if view.source == include_bytes!("../fixtures/relations/syntax_child/input.html") =>
        {
            &[
                1, 3, 5, 8, 11, 14, 16, 18, 21, 24, 27, 30, 33, 35, 38, 41, 43, 45, 48, 51, 54, 55,
                58, 60, 2, 4, 6, 7, 9, 10, 12, 13, 15, 17, 19, 20, 22, 23, 25, 26, 28, 29, 31, 32,
                34, 36, 37, 39, 40, 42, 44, 46, 47, 49, 50, 52, 53, 56, 57, 59, 61, 62, 63, 64, 65,
                66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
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

/// Walks one fixture file and returns its decoded rows for `relation` using DFS pre-order node ids.
pub(super) fn read_catalog_fixture(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    relation: Relation,
    shown: &str,
    source: &[u8],
    seen_spelled: &mut BTreeSet<String>,
) -> Result<Reading, String> {
    let walk = linked.as_ref().walk.as_ref();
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
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut out = None;
    super::tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        Decode {
            seen_spelled,
            shown,
            source,
            relation,
            vocabulary: &vocabulary,
            unknowns,
            out: &mut out,
        },
    )
    .map_err(|err| format!("walk of {shown} for {relation:?} failed: {err:?}"))?;
    out.ok_or_else(|| format!("{shown}: no visit for {relation:?}"))
}

/// Exact expected `(walk, project)` coverage pair for every catalog relation of HTML.
const fn expected_coverage(relation: Relation) -> (Coverage, Coverage) {
    match relation {
        // 12 walk-answered syntax relations.
        Relation::Comment
        | Relation::Defines
        | Relation::Prose
        | Relation::Reference
        | Relation::Scope
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SourceLocation
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree => (Coverage::Answers, Coverage::Elsewhere),

        // 8 manifest relations absent with NoManifests.
        Relation::AnalyzedSource
        | Relation::FilePackage
        | Relation::ManifestDiagnostic
        | Relation::ModuleIdentity
        | Relation::PackageDependency
        | Relation::ProjectNamespaceMembership
        | Relation::SourceDependency
        | Relation::WorkspaceMember => (
            Coverage::Elsewhere,
            Coverage::Absent(AbsenceCause::NoManifests),
        ),

        // 5 engine filesystem relations.
        Relation::FilesystemExecutable
        | Relation::FilesystemFile
        | Relation::FilesystemLine
        | Relation::FilesystemLineCount
        | Relation::FilesystemReadFailure => (Coverage::Elsewhere, Coverage::Elsewhere),

        // 15 walk relations absent by NoSuchConstruct.
        Relation::Annotates
        | Relation::Assigns
        | Relation::CallArgument
        | Relation::Decorates
        | Relation::Directive
        | Relation::Entry
        | Relation::Function
        | Relation::Inherits
        | Relation::Mapping
        | Relation::Parameter
        | Relation::Resolves
        | Relation::SequenceElement
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::Visibility => (
            Coverage::Absent(AbsenceCause::NoSuchConstruct),
            Coverage::Elsewhere,
        ),

        // Remaining walk relations absent with NotYetRead.
        Relation::AnnotationEvaluation
        | Relation::AttributePath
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
        | Relation::Identifier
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

/// Checks exact `(walk, project)` coverage verdicts across the entire catalog for HTML.
fn check_catalog_coverage(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    covered: &[Relation],
) {
    let walk = linked.as_ref().walk.as_ref();
    let project = linked.as_ref().project.as_ref();
    let mut answered = 0_usize;
    for &relation in ryo_provider_fixtures::catalog(QuietKit).all() {
        let got = (walk.coverage(relation), project.coverage(relation));
        let want = expected_coverage(relation);
        assert_eq!(
            got, want,
            "exact coverage mismatch for {relation:?}: got {got:?}, expected {want:?}"
        );
        if got.0 == Coverage::Answers {
            answered += 1_usize;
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
        answered, 12,
        "HTML walk must answer exactly 12 catalog relations"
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

/// Walks every `.html` / `.htm` fixture under `tests/fixtures/{suite,corpus,spelled,allocation}`
/// and records every spelled token kind seen.
fn walk_pinned_fixtures(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<usize, String> {
    let walk = linked.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    let mut walked = 0_usize;

    for folder in ["suite", "corpus", "spelled", "allocation"] {
        let dir = fixtures_root.join(folder);
        let mut files = Vec::new();
        collect_files(fixtures_root, &dir, &mut files)?;
        for rel in files {
            let ext = rel.extension().and_then(|value| value.to_str());
            if ext != Some("html") && ext != Some("htm") {
                continue;
            }
            let full = fixtures_root.join(&rel);
            let bytes = std::fs::read(&full)
                .map_err(|err| format!("read fixture {}: {err}", full.display()))?;
            let shown = rel.to_string_lossy().replace('\\', "/");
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
            reader
                .visit(visit, &mut symbols, &mut |file, _syms| {
                    contract::record_spelled_kinds(
                        file.tree,
                        file.words,
                        &vocabulary.kinds.0,
                        seen_spelled,
                    );
                })
                .map_err(|err| format!("walk of {shown} failed: {err:?}"))?;
            walked += 1_usize;
        }
    }
    Ok(walked)
}

/// Runs the full HTML conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let relations_dir = fixtures_root.join("relations");

    let expected_list = relations::catalog_fixtures();
    let expected_folders: BTreeSet<&str> = expected_list
        .iter()
        .map(|item| item.expected.relation)
        .collect();

    // Reject unknown relation folders under tests/fixtures/relations/.
    let entries = std::fs::read_dir(&relations_dir)
        .map_err(|err| format!("read {}: {err}", relations_dir.display()))?;
    for entry in entries {
        let item = entry.map_err(|err| format!("read relation entry: {err}"))?;
        if !item.path().is_dir() {
            continue;
        }
        let folder = item.file_name();
        let name = folder
            .to_str()
            .ok_or_else(|| "non-utf8 relation folder".to_owned())?;
        assert!(
            expected_folders.contains(name),
            "unknown relation folder under tests/fixtures/relations/: {name}"
        );
    }

    let mut covered = Vec::with_capacity(expected_list.len());
    let mut seen_spelled = BTreeSet::new();
    for item in &expected_list {
        let folder = item.expected.relation;
        let input_path = relations_dir.join(folder).join("input.html");
        let bytes = std::fs::read(&input_path)
            .map_err(|err| format!("read {}: {err}", input_path.display()))?;
        let shown = format!("{folder}/input.html");
        let actual =
            read_catalog_fixture(&linked, item.relation, &shown, &bytes, &mut seen_spelled)?;
        assert_eq!(
            actual, item.expected.reading,
            "conformance row mismatch for {folder} ({:?})",
            item.relation
        );
        covered.push(item.relation);
    }

    check_catalog_coverage(&linked, &covered);
    let walked = walk_pinned_fixtures(&linked, &fixtures_root, &mut seen_spelled)?;
    assert!(walked >= 100, "expected pinned HTML suite fixtures to walk");
    contract::verify_spelled_kind_coverage(&linked, &seen_spelled)?;
    let mut heap_reads = 0_usize;
    let project =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_project_wanted_gate(BrokenManifestProbe::None, PerFileSupport::Unsupported);
    assert_eq!(heap_reads, 0, "project must not measure heap usage");
    project.map_err(|err| format!("html project wanted-gate contract failed: {err}"))?;
    let render =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_render_capability(
            SourcePath::from("probe.html"),
            ByteSlice::from(b"<div>hello</div>".as_slice()),
            RenderSupport::Unsupported,
        );
    assert_eq!(heap_reads, 0, "render must not measure heap usage");
    render.map_err(|err| format!("html render capability contract failed: {err}"))?;
    Ok(())
}

/// Inspect one file with the selected worker's bound facts.
struct Decode<'a> {
    /// Kinds seen with at least one nonempty spelling.
    seen_spelled: &'a mut BTreeSet<String>,
    /// File path displayed in decoded rows.
    shown: &'a str,
    /// Source text supplied to the parser.
    source: &'a [u8],
    /// Relation under test.
    relation: Relation,
    /// Names of the worker’s kinds and fields.
    vocabulary: &'a WalkVocabulary,
    /// Declared reasons for unresolved names.
    unknowns: &'a [UnknownName],
    /// Decoded rows and recorded fill answer.
    out: &'a mut Option<Reading>,
}
impl CheckFile for Decode<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            seen_spelled,
            shown,
            source,
            relation,
            vocabulary,
            unknowns,
            out,
        } = self;

        contract::record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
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
                symbols,
                kinds: &vocabulary.kinds.0,
                fields: &file.fields.0,
                source,
                shown,
                dfs_map: &dfs_map,
            };
            *out = Some(Reading {
                rows: project_tree_relation(native, &view),
                answer: None,
            });
            return;
        }
        let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
        let demand = contract::all_columns(kinds.len());
        let mut sink = ColumnSink::default();
        let answer = super::tables_fake::fill(facts, relation, &demand, file.fact_words, &mut sink);
        let shape = rows::validate_fill(
            relation,
            &answer,
            &FactAnswer::Answered(FillExtent::Asked),
            &sink.columns,
            kinds.len(),
        );
        assert!(shape.is_ok(), "{shown}: {shape:?}");
        let lookup = &*file.fact_words;
        let decoded = contract::decode_columns(&sink, kinds, lookup, source, shown, unknowns);
        *out = Some(Reading {
            rows: remap_nodes(decoded, &dfs_map),
            answer: Some(answer),
        });
    }
}
