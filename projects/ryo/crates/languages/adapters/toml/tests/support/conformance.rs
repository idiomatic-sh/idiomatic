//! Conformance runner for `idiomatic-sh-ryo-toml`:
//! - verifies all 11 catalog relation fixtures against `expected.rs`,
//! - rejects unknown relation folders under `tests/fixtures/relations/`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - verifies every spelled kind in `vocabulary()` is seen across fixture walks,
//! - walks every pinned TOML file in `tests/fixtures/suite/` and `tests/fixtures/corpus/`.
use super::contract::{Cell, QuietKit, Reading, offset_to_point};
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::{contract, relations};
use crate::support::contract::FixtureLanguage;
use ryo_language::AbsenceCause;
use ryo_language::CatalogServicePort as _;
use ryo_language::Demand;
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
        next = next.saturating_add(1);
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
                        // Synthetic diagnostic node IDs carry bit 31 (`0x8000_0000`).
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
            if view.source == include_bytes!("../fixtures/relations/syntax_tree/input.toml") =>
        {
            &[0, 1, 2, 3, 4, 5, 6, 7, 8]
        }
        TreeRelation::SyntaxChild
            if view.source == include_bytes!("../fixtures/relations/syntax_child/input.toml") =>
        {
            &[1, 2, 3, 4, 5, 6, 7, 8]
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

/// Walks one fixture file and returns its decoded rows for `relation` using DFS pre-order node ids,
/// recording every spelled token kind seen into `seen_spelled`.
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
    let mut result_rows: Option<Reading> = None;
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
            result_rows: &mut result_rows,
        },
    )
    .map_err(|err| format!("walk failed for {shown}: {err:?}"))?;
    result_rows.ok_or_else(|| format!("visit callback did not execute for {shown}"))
}

/// Checks every catalog relation's `Coverage` matches TOML's declared partition.
fn check_coverage(linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>) {
    let walk = linked.as_ref().walk.as_ref();
    let mut answered = 0_usize;
    let mut elsewhere = 0_usize;
    let mut absent = 0_usize;
    for &rel in ryo_provider_fixtures::catalog(QuietKit).all() {
        match walk.coverage(rel) {
            Coverage::Answers => answered += 1,
            Coverage::Elsewhere => elsewhere += 1,
            Coverage::Absent(_) => absent += 1,
        }
    }
    assert_eq!(
        answered, 11,
        "TOML must answer exactly 11 catalog relations"
    );
    assert_eq!(
        elsewhere, 13,
        "TOML must mark exactly 13 manifest/filesystem relations Elsewhere"
    );
    assert_eq!(
        answered + elsewhere + absent,
        ryo_provider_fixtures::catalog(QuietKit).all().len(),
        "every catalog relation must be accounted for"
    );
    assert_eq!(
        walk.coverage(Relation::Directive),
        Coverage::Absent(AbsenceCause::NoSuchConstruct),
        "Directive must be Absent(NoSuchConstruct)"
    );
    assert_eq!(
        walk.coverage(Relation::Prose),
        Coverage::Absent(AbsenceCause::NotADocument),
        "Prose must be Absent(NotADocument)"
    );
    assert_eq!(
        walk.coverage(Relation::Function),
        Coverage::Absent(AbsenceCause::NotCode),
        "Function must be Absent(NotCode)"
    );
}

/// Collects all files under `root` recursively, sorted by path.
fn collect_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries =
            std::fs::read_dir(&dir).map_err(|err| format!("read dir {}: {err}", dir.display()))?;
        for entry in entries {
            let path = entry
                .map_err(|err| format!("read entry in {}: {err}", dir.display()))?
                .path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Walks every pinned file in `dir` whose filename is recognized by `linked`, filling all answered
/// catalog relations and recording spelled kinds.
fn walk_pinned_dir(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    dir: &Path,
    seen_spelled: &mut BTreeSet<String>,
) -> Result<usize, String> {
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
    let demands: Vec<Demand> = answered
        .iter()
        .map(|rel| {
            contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(*rel).len())
        })
        .collect();
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let mut walked_count = 0_usize;
    for path in collect_files(dir)? {
        let Some(name) = path.file_name().and_then(|file_name| file_name.to_str()) else {
            continue;
        };
        if walk.recognizes(SourcePath::from(name)) != Recognition::Reads {
            continue;
        }
        let bytes =
            std::fs::read(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(name),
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
                path: &path,
                answered: &answered,
                demands: &demands,
                sink: &mut sink,
                seen_spelled,
                vocabulary: &vocabulary,
            },
        )
        .map_err(|err| format!("walk of {} failed: {err:?}", path.display()))?;
        walked_count += 1;
    }
    Ok(walked_count)
}

/// Runs the full TOML conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_toml::factory::new failed: {err}"))?;
    check_coverage(&linked);

    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    let relations_dir = fixtures_root.join("relations");
    let fixtures = relations::catalog_fixtures();
    assert_eq!(fixtures.len(), 11, "expected 11 TOML relation fixtures");

    // Verify no unknown relation folder exists under tests/fixtures/relations/.
    let declared_folders: BTreeSet<&str> =
        fixtures.iter().map(|item| item.expected.relation).collect();
    let entries = std::fs::read_dir(&relations_dir)
        .map_err(|err| format!("read {}: {err}", relations_dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|err| format!("read entry in relations: {err}"))?
            .path();
        if path.is_dir()
            && let Some(folder) = path.file_name().and_then(|name| name.to_str())
        {
            assert!(
                declared_folders.contains(folder),
                "unknown relation fixture folder `{folder}` in {}",
                relations_dir.display()
            );
        }
    }

    let mut seen_spelled = BTreeSet::new();
    for item in &fixtures {
        let folder = item.expected.relation;
        let input_path = relations_dir.join(folder).join("input.toml");
        let bytes = std::fs::read(&input_path)
            .map_err(|err| format!("read {}: {err}", input_path.display()))?;
        let shown = format!("{folder}/input.toml");
        let got = read_catalog_fixture(&linked, item.relation, &shown, &bytes, &mut seen_spelled)?;
        assert_eq!(
            got, item.expected.reading,
            "conformance row mismatch for relation `{folder}`"
        );
    }

    let spelled_count =
        walk_pinned_dir(&linked, &fixtures_root.join("spelled"), &mut seen_spelled)?;
    assert!(spelled_count > 0, "must walk at least one spelled fixture");
    let corpus_count = walk_pinned_dir(&linked, &fixtures_root.join("corpus"), &mut seen_spelled)?;
    assert!(corpus_count > 0, "must walk at least one corpus file");
    let suite_count = walk_pinned_dir(&linked, &fixtures_root.join("suite"), &mut seen_spelled)?;
    assert!(suite_count > 0, "must walk at least one suite file");

    contract::verify_spelled_kind_coverage(&linked, &seen_spelled)?;
    let mut heap_reads = 0_usize;
    let project =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_project_wanted_gate(BrokenManifestProbe::None, PerFileSupport::Unsupported);
    assert_eq!(heap_reads, 0, "project must not measure heap usage");
    project.map_err(|err| format!("toml project wanted-gate contract failed: {err}"))?;
    let render =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_render_capability(
            SourcePath::from("probe.toml"),
            ByteSlice::from(b"key = \"value\"\n".as_slice()),
            RenderSupport::Unsupported,
        );
    assert_eq!(heap_reads, 0, "render must not measure heap usage");
    render.map_err(|err| format!("toml render capability contract failed: {err}"))?;
    Ok(())
}

/// Inspect the selected worker's output while the file is borrowed.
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
    result_rows: &'a mut Option<Reading>,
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
            result_rows,
        } = self;

        contract::record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
        let dfs_map = dfs_order_map(file.tree);
        let native = if relation == Relation::SyntaxTree {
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
        if let Some(tree_rel) = native {
            let view = TreeView {
                tree: file.tree,
                words: file.words,
                symbols,
                kinds: &vocabulary.kinds.0,
                fields: &vocabulary.fields.0,
                source,
                shown,
                dfs_map: &dfs_map,
            };
            *result_rows = Some(Reading {
                rows: project_tree_relation(tree_rel, &view),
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
        *result_rows = Some(Reading {
            rows: remap_nodes(decoded, &dfs_map),
            answer: Some(answer),
        });
    }
}

/// Inspect the selected worker's output while the file is borrowed.
struct Corpus<'a> {
    /// Path for reporting refusals.
    path: &'a Path,
    /// All non-tree relations the provider advertises.
    answered: &'a [Relation],
    /// Full-column requests for each of these relations.
    demands: &'a [Demand],
    /// Reusable output sink.
    sink: &'a mut ColumnSink,
    /// Kinds observed with nonempty spellings.
    seen_spelled: &'a mut BTreeSet<String>,
    /// Names for the worker's syntax kinds.
    vocabulary: &'a WalkVocabulary,
}
impl CheckFile for Corpus<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _syms: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            path,
            answered,
            demands,
            sink,
            seen_spelled,
            vocabulary,
        } = self;

        contract::record_spelled_kinds(file.tree, file.words, &vocabulary.kinds.0, seen_spelled);
        for (&rel, demand) in answered.iter().zip(demands.iter()) {
            sink.recycle();
            let answer = super::tables_fake::fill(facts, rel, demand, file.fact_words, sink);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "pinned walk refused {rel:?} on {}: {answer:?}",
                path.display()
            );
        }
    }
}
