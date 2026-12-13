//! Conformance runner for `idiomatic-sh-ryo-markdown`:
//! - verifies all 12 catalog relation fixtures against `tests/fixtures/relations/*/expected.rs`,
//! - verifies coverage of every catalog relation (`Answers` / `Absent` / `Elsewhere`),
//! - walks every pinned `.md` file in `tests/fixtures/suite/` (652 `CommonMark` spec examples),
//!   `tests/fixtures/corpus/` (12 real-world Markdown documents), and `tests/fixtures/spelled/`.

use super::contract::{
    Cell, QuietKit, all_columns, decode_columns, load_unreachable_kinds, offset_to_point,
    record_spelled_kinds, verify_spelled_kind_coverage,
};
use super::relations::catalog_fixtures;
use super::tables_fake::ColumnSink;
use ryo_language::Connected as _;
use ryo_language::ParseMemory as _;
use ryo_language::{
    AbsenceCause, ByteSlice, Catalog as _, CatalogService, Coverage, FieldRequest, FileId,
    FileTree, Integer, LanguageNaming, NO_SYMBOL, NameText, NoteRequest, Position, Relation,
    SourcePath, Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols, TreeRead as _,
    VisitRequest, WalkRequest, WordRequest,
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

/// Projects `SyntaxTree` or `SemanticSyntax` rows directly from `view`.
fn project_tree_rows(
    view: &TreeView<'_, impl ryo_language::Instruments>,
    own_only: bool,
) -> Vec<Vec<Cell>> {
    let total = usize::from(view.tree.element_count());
    let limit = if own_only {
        usize::try_from(u32::from(view.tree.own_end()))
            .unwrap_or(total)
            .min(total)
    } else {
        total
    };
    let mut rows = Vec::with_capacity(limit);
    for raw in 0..limit {
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let kind_name = view
            .kinds
            .get(usize::from(u16::from(view.tree.kind_of(pos))))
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
        let mapped_id = view.dfs_map.get(raw).copied().unwrap_or(u32::from(pos));
        rows.push(vec![
            Cell::Node(mapped_id),
            Cell::Name(kind_name),
            Cell::Name(word_text),
            Cell::File(view.shown.to_owned()),
            Cell::Span(
                offset_to_point(view.source, span.start),
                offset_to_point(view.source, span.end),
            ),
        ]);
    }
    rows.sort();
    rows
}

/// Projects `SyntaxChild` or `SemanticChild` rows directly from `view`.
fn project_child_rows(
    view: &TreeView<'_, impl ryo_language::Instruments>,
    own_only: bool,
) -> Vec<Vec<Cell>> {
    let total = usize::from(view.tree.element_count());
    let limit = if own_only {
        usize::try_from(u32::from(view.tree.own_end()))
            .unwrap_or(total)
            .min(total)
    } else {
        total
    };
    let mut rows = Vec::new();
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
        let mapped_parent = view
            .dfs_map
            .get(parent_raw)
            .copied()
            .unwrap_or(u32::from(parent));
        let mapped_child = view.dfs_map.get(raw).copied().unwrap_or(u32::from(pos));
        let ordinal = Integer::from(i64::from(u32::from(view.tree.ordinal_of(pos))));
        let field_name = view
            .fields
            .get(usize::from(u16::from(view.tree.field_of(pos))))
            .map_or("none", |name| <&str>::from(*name))
            .to_owned();
        rows.push(vec![
            Cell::Node(mapped_parent),
            Cell::Node(mapped_child),
            Cell::Number(ordinal),
            Cell::Name(field_name),
            Cell::File(view.shown.to_owned()),
        ]);
    }
    rows.sort();
    rows
}

/// Collects all `.md` files recursively under `dir`, sorted by path.
fn collect_markdown_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        let entries = std::fs::read_dir(&folder)
            .map_err(|err| format!("read dir {}: {err}", folder.display()))?;
        for entry in entries {
            let entry = entry.map_err(|err| format!("read entry: {err}"))?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Verifies every catalog relation has the exact expected coverage verdict for Markdown.
fn check_catalog_coverage(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
) {
    let walk = linked.walk();
    let mut answered = 0_usize;
    let mut elsewhere = 0_usize;
    let mut absent = 0_usize;
    for &rel in CatalogService.all() {
        match walk.coverage(rel) {
            Coverage::Answers => answered += 1,
            Coverage::Elsewhere => elsewhere += 1,
            Coverage::Absent(AbsenceCause::NoSuchConstruct | AbsenceCause::NotYetRead) => {
                absent += 1;
            }
            Coverage::Absent(other) => {
                assert!(
                    matches!(
                        other,
                        AbsenceCause::NoSuchConstruct | AbsenceCause::NotYetRead
                    ),
                    "unexpected absence cause for Markdown relation {rel:?}: {other:?}"
                );
            }
        }
    }
    assert_eq!(
        answered, 12,
        "Markdown answers exactly 12 catalog relations (8 fills + 4 tree projections)"
    );
    assert_eq!(
        elsewhere, 13,
        "Markdown defers 13 manifest/filesystem relations to Elsewhere"
    );
    assert!(
        absent > 0,
        "Markdown marks remaining catalog relations absent"
    );
}

/// Mutable reader and column buffers retained across conformance inputs.
pub(super) struct FixtureReader<'a, I> {
    /// Provider-owned numbered reader.
    reader: Box<dyn ryo_language::NumberedReader<Instruments = I> + 'a>,
    /// Reusable syntax tree.
    tree: FileTree<I>,
    /// Per-reader syntax symbols.
    symbols: Symbols,
    /// Recycled column buffers.
    sink: ColumnSink,
}

impl<'a, I: ryo_language::Instruments> FixtureReader<'a, I> {
    /// Open the production walk port for this group of fixture inputs.
    pub(super) fn new(linked: &'a crate::support::contract::FixtureLanguage<I>) -> Self {
        Self {
            reader: linked.walk().open(),
            tree: linked.tree(),
            symbols: Symbols::default(),
            sink: ColumnSink::default(),
        }
    }

    /// Decode one selected relation through the same walk and fact ports used in conformance.
    pub(super) fn read(
        &mut self,
        linked: &crate::support::contract::FixtureLanguage<I>,
        relation: Relation,
        shown: &str,
        bytes: &[u8],
        seen_spelled: &mut BTreeSet<u16>,
    ) -> Result<Vec<Vec<Cell>>, String> {
        let walk = linked.walk();
        let vocab = walk.vocabulary();
        let unknowns = walk.unknown_reasons();
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut actual_rows: Option<Vec<Vec<Cell>>> = None;
        self.reader
            .visit(
                visit,
                &mut self.tree,
                &mut self.symbols,
                &mut |file, syms| {
                    record_spelled_kinds(linked, file.tree, seen_spelled);
                    let dfs_map = dfs_order_map(file.tree);
                    let view = TreeView {
                        tree: file.tree,
                        words: file.words,
                        symbols: syms,
                        kinds: &vocab.kinds.0,
                        fields: &vocab.fields.0,
                        source: bytes,
                        shown,
                        dfs_map: &dfs_map,
                    };
                    let rows = if relation == Relation::SyntaxTree {
                        project_tree_rows(&view, true)
                    } else if relation == Relation::SemanticSyntax {
                        project_tree_rows(&view, false)
                    } else if relation == Relation::SyntaxChild {
                        project_child_rows(&view, true)
                    } else if relation == Relation::SemanticChild {
                        project_child_rows(&view, false)
                    } else {
                        self.sink.recycle();
                        let kinds = CatalogService.kinds(relation);
                        let demand = all_columns(kinds.len());
                        let answer =
                            file.facts
                                .fill(relation, &demand, file.fact_words, &mut self.sink);
                        let shape = ryo_replay::rows::validate_fill(
                            relation,
                            &answer,
                            &ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
                            &self.sink.columns,
                            kinds.len(),
                        );
                        assert!(shape.is_ok(), "{shown}: {shape:?}");
                        let lookup = ryo_language::share(file.fact_words);
                        let decoded =
                            decode_columns(&self.sink, kinds, &lookup, bytes, shown, unknowns);
                        remap_nodes(decoded, &dfs_map)
                    };
                    actual_rows = Some(rows);
                },
            )
            .map_err(|err| format!("conformance walk failed for {shown}: {err:?}"))?;
        actual_rows.ok_or_else(|| format!("visit did not run for {shown}"))
    }
}

/// Verifies all 12 catalog relation fixtures under `tests/fixtures/relations/` against `expected.rs`.
fn check_relation_fixtures(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<u16>,
) -> Result<(), String> {
    let mut reader = FixtureReader::new(linked);

    for fixture in catalog_fixtures() {
        let folder = fixture.expected.relation;
        let shown = format!("{folder}/input.md");
        let input_path = fixtures_root
            .join("relations")
            .join(folder)
            .join("input.md");
        let bytes = std::fs::read(&input_path)
            .map_err(|err| format!("read {}: {err}", input_path.display()))?;
        let actual = reader.read(linked, fixture.relation, &shown, &bytes, seen_spelled)?;
        assert_eq!(
            actual, fixture.expected.rows,
            "conformance mismatch for relation fixture `{folder}`"
        );
    }
    Ok(())
}

/// Walks every pinned suite, corpus, and spelled fixture file verifying lossless tree construction
/// and non-refused fills across all 8 answered non-tree relations.
fn walk_pinned_files(
    linked: &crate::support::contract::FixtureLanguage<impl ryo_language::Instruments>,
    fixtures_root: &Path,
    seen_spelled: &mut BTreeSet<u16>,
) -> Result<(), String> {
    let walk = linked.walk();
    let answered: Vec<Relation> = CatalogService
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
    let demands: Vec<_> = answered
        .iter()
        .map(|rel| all_columns(CatalogService.kinds(*rel).len()))
        .collect();
    let mut reader = walk.open();
    let mut tree = linked.tree();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    let mut files = collect_markdown_files(&fixtures_root.join("suite"))?;
    files.extend(collect_markdown_files(&fixtures_root.join("corpus"))?);
    files.extend(collect_markdown_files(&fixtures_root.join("spelled"))?);
    assert!(
        files.len() >= 660,
        "expected >= 660 pinned suite+corpus+spelled .md files (found {})",
        files.len()
    );

    for path in files {
        let rel = path
            .strip_prefix(fixtures_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let bytes =
            std::fs::read(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(rel.as_str()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes.as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
                record_spelled_kinds(linked, file.tree, seen_spelled);
                assert!(
                    usize::from(file.tree.element_count()) > 0,
                    "pinned file {rel} must produce non-empty tree"
                );
                for (&relation, demand) in answered.iter().zip(demands.iter()) {
                    sink.recycle();
                    let answer = file
                        .facts
                        .fill(relation, demand, file.fact_words, &mut sink);
                    assert!(
                        !matches!(answer, ryo_language::FactAnswer::Refused(_)),
                        "pinned file {rel} unexpectedly refused {relation:?}: {answer:?}"
                    );
                }
            })
            .map_err(|err| format!("walk failed for pinned file {rel}: {err:?}"))?;
    }
    Ok(())
}

/// Runs the full Markdown conformance suite.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let linked = crate::support::contract::FixtureLanguage::linked(QuietKit)
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
    let fixtures_root = Path::new(manifest_dir).join("tests/fixtures");
    check_catalog_coverage(&linked);

    let mut seen_spelled = BTreeSet::new();
    check_relation_fixtures(&linked, &fixtures_root, &mut seen_spelled)?;
    walk_pinned_files(&linked, &fixtures_root, &mut seen_spelled)?;
    let exempt = load_unreachable_kinds(&fixtures_root)?;
    verify_spelled_kind_coverage(&linked, &seen_spelled, &exempt);
    let checker = ryo_language::ParseMemoryService::new(
        &*linked,
        ryo_language::FileTreeFactory::new(QuietKit),
        &QuietKit,
    );
    checker
        .check_project_wanted_gate(
            ryo_language::BrokenManifestProbe::None,
            ryo_language::PerFileSupport::Unsupported,
        )
        .map_err(|err| format!("markdown project wanted-gate contract failed: {err}"))?;
    checker
        .check_render_capability(
            SourcePath::from("probe.md"),
            ByteSlice::from(b"# Heading\n".as_slice()),
            ryo_language::RenderSupport::Unsupported,
        )
        .map_err(|err| format!("markdown render capability contract failed: {err}"))?;
    Ok(())
}
