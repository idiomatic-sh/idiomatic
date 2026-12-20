//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-go`:
//! - paired parser-only (`tree-sitter-go` parse + `TreeCursor` preorder traversal into a discard
//!   writer) vs full `WalkServicePort` comparison (`walk_blocks <= parser_blocks` over 3 paired
//!   warm-ups and 2 windows of 20 runs),
//! - non-vacuous zero-allocation column reuse across all 19 non-tree Go catalog relations
//!   (including `.go`, `go.mod` for `Entry`/`Mapping`, and broken Go for `SyntaxError`), plus a
//!   negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.

use super::observe::Observe as _;
use super::observe::QuietKit;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::{contract, growth};
use dhat::{HeapStats, Profiler};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::Demand;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::KindBits;
use ryo_language::Offset;
use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;
use ryo_language::walk::concepts::parse_memory::types::HeapBytes;
use ryo_language::walk::concepts::parse_memory::types::ParseMemoryMultiplier;
use ryo_language::walk::concepts::parse_memory::types::ParseMemorySample;
use ryo_language::walk::concepts::parse_memory::types::ScratchShrinkSample;
use std::path::{Path, PathBuf};
use tree_sitter::{Parser, Tree};
/// Number of paired warm-up iterations before each measurement window.
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window.
const WINDOW_RUNS: usize = 20;

/// Reference tree writer used as the parser-only sink in `paired_allocation_comparison`:
/// walks the raw `tree-sitter-go` CST into the reference tree without any Go domain translation.
#[derive(Default)]
struct DiscardWriter {
    /// Count of syntax nodes visited so the traversal cannot be optimized away.
    elements: usize,
}

impl DiscardWriter {
    /// Traverses `tree` in preorder using `TreeCursor`, writing nodes and leaves into `out`.
    fn read_tree(&mut self, tree: &Tree, out: &mut impl TreeRead) {
        let mut cursor = tree.walk();
        let kind_zero = KindBits::from(0_u16);
        loop {
            let node = cursor.node();
            self.elements = self.elements.saturating_add(1);
            let start = Offset::from(u32::try_from(node.start_byte()).unwrap_or(u32::MAX));
            let end = Offset::from(u32::try_from(node.end_byte()).unwrap_or(u32::MAX));
            if cursor.goto_first_child() {
                out.enter_node(kind_zero, FieldCode::NO_FIELD, start);
                continue;
            }
            out.token(kind_zero, FieldCode::NO_FIELD, start, end);
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
                let parent_end =
                    Offset::from(u32::try_from(cursor.node().end_byte()).unwrap_or(u32::MAX));
                out.leave_node(parent_end);
            }
        }
    }
}

/// Non-reusing `TableFill` sink used as a negative control: `take()` always returns `Vec::new()`.
#[derive(Default)]
struct NonReusingSink {
    /// Columns submitted by the fill.
    columns: Vec<Vec<CellWord>>,
}

impl TableFill for NonReusingSink {
    fn take(&mut self) -> CellColumn {
        CellColumn(Vec::new())
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.columns.push(cells);
    }
}

/// Collects all non-tree catalog relations answered by `linked`.
fn non_tree_answered(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Vec<Relation> {
    let walk = linked.as_ref().walk.as_ref();
    ryo_provider_fixtures::catalog(QuietKit)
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
        .collect()
}

/// Runs one file walk + full catalog fill reusing `reader`, `tree`, `symbols`, and `sink`.
fn walk_and_fill<R>(
    reader: &mut R,
    answered: &[Relation],

    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    path: &str,
    source: &[u8],
) -> Result<usize, String>
where
    R: NumberedReader,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut rows_written = 0_usize;

    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        Batch {
            answered,
            sink,
            rows_written: &mut rows_written,
        },
    )
    .map_err(|err| format!("allocation walk failed for {path}: {err:?}"))?;

    Ok(rows_written)
}

/// Collects sorted `.go` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("go") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .go sample"
    );
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let name = path
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .ok_or_else(|| format!("non-utf8 sample name: {}", path.display()))?
            .to_owned();
        let bytes =
            std::fs::read(&path).map_err(|err| format!("read sample {}: {err}", path.display()))?;
        out.push((name, bytes));
    }
    Ok(out)
}

/// Paired parser-only (`tree-sitter-go` parse + preorder `TreeCursor` into `DiscardWriter`) vs
/// full `WalkServicePort` comparison: 3 paired warm-ups followed by two separate windows of 20
/// traversals per sample.
fn paired_allocation_comparison(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    samples: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut ref_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut symbols = Symbols::default();
    let kind_count = walk.kind_count();
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_go::LANGUAGE.into())
        .map_err(|err| format!("tree-sitter-go set_language failed: {err}"))?;

    for (name, bytes) in samples {
        assert!(!bytes.is_empty(), "empty paired allocation sample {name}");
        let text = std::str::from_utf8(bytes)
            .map_err(|err| format!("allocation sample {name} must be UTF-8: {err}"))?;
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(name.as_str()),
                file: FileId::from(0_u32),
                source: ByteSlice::from(bytes.as_slice()),
                fields: FieldRequest::Unwanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };

        let mut run_walk = || -> Result<(), String> {
            let mut visited = false;
            reader
                .visit(visit, &mut symbols, &mut |file, _syms| {
                    visited = true;
                    let tree = std::hint::black_box(file.tree);
                    assert!(
                        usize::from(ryo_language::FileSummary::from(tree).elements) > 0,
                        "paired walk published an empty tree for {name}"
                    );
                })
                .map_err(|err| format!("paired walk failed for {name}: {err:?}"))?;
            assert!(visited, "paired walk callback did not execute for {name}");
            Ok(())
        };

        let mut run_parser = || -> Result<(), String> {
            let parsed = parser
                .parse(text, None)
                .ok_or_else(|| format!("tree-sitter-go returned None for {name}"))?;
            let ref_writer = TreeRead::writer(&mut ref_tree, kind_count);
            let mut discard = DiscardWriter::default();
            discard.read_tree(&parsed, ref_writer);
            let built = TreeRead::finished(ref_writer);
            let tree = std::hint::black_box(built.as_ref());
            assert_eq!(
                usize::from(ryo_language::FileSummary::from(tree).elements),
                discard.elements,
                "reference tree must publish every visited element on {name}"
            );
            assert!(
                discard.elements > 0,
                "parser reference traversal visited 0 elements for {name}"
            );
            Ok(())
        };

        for _ in 0..WARMUP_RUNS {
            run_walk()?;
            run_parser()?;
        }

        let before_walk = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_walk()?;
        }
        let after_walk = HeapStats::get();

        let before_parser = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_parser()?;
        }
        let after_parser = HeapStats::get();

        let walk_blocks = after_walk
            .total_blocks
            .saturating_sub(before_walk.total_blocks);
        let parser_blocks = after_parser
            .total_blocks
            .saturating_sub(before_parser.total_blocks);
        let walk_retained_bytes = after_walk.curr_bytes.saturating_sub(before_walk.curr_bytes);
        let walk_retained_blocks = after_walk
            .curr_blocks
            .saturating_sub(before_walk.curr_blocks);

        assert_eq!(
            walk_retained_bytes, 0,
            "paired walk retained {walk_retained_bytes} bytes on {name}"
        );
        assert_eq!(
            walk_retained_blocks, 0,
            "paired walk retained {walk_retained_blocks} blocks on {name}"
        );
        // Both warmed readers may reuse every Rust buffer. The lifecycle and
        // non-reusing fill controls above establish that DHAT sees allocations.
        // A zero reference budget therefore requires a zero-allocation walk.
        assert!(
            walk_blocks <= parser_blocks,
            "paired allocation regression on {name}: walk allocated {walk_blocks} Rust heap blocks vs parser's {parser_blocks} blocks over {WINDOW_RUNS} runs"
        );
    }
    Ok(())
}

/// Walks one file and fills a single catalog `rel`, optionally measuring fill-only DHAT stats.
fn fill_one_relation<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    rel: Relation,
    (path, src): (&str, &str),
    measure: bool,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(src.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let demand = contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len());
    let mut rows = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;

    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        Reuse {
            sink,
            rel,
            demand: &demand,
            measure,
            rows: &mut rows,
            fill_blocks: &mut fill_blocks,
            fill_retained: &mut fill_retained,
        },
    )
    .map_err(|err| format!("reuse visit failed for {rel:?}: {err:?}"))?;

    Ok((rows, fill_blocks, fill_retained))
}

/// Negative control: a sink whose `take()` returns `Vec::new()` must allocate blocks on fill.
fn check_non_reusing_negative_control<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    source: &str,
) -> Result<(), String>
where
    R: NumberedReader,
{
    let demand = contract::all_columns(
        ryo_provider_fixtures::catalog(QuietKit)
            .kinds(Relation::Function)
            .len(),
    );
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("negative_control.go"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut control_blocks = 0_u64;
    let mut control_rows = 0_usize;

    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        Negative {
            demand: &demand,
            control_blocks: &mut control_blocks,
            control_rows: &mut control_rows,
        },
    )
    .map_err(|err| format!("negative control visit failed: {err:?}"))?;

    assert_eq!(
        control_rows, 32,
        "negative control should emit 32 function rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second, strictly larger file reuses pooled column buffers with zero
/// retained heap growth and zero extra column allocations across all 19 non-tree Go catalog
/// relations, and verifies a non-reusing sink fails the zero-allocation invariant.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(linked);

    let warmup_go = growth::generated_module(48);
    let first_go = growth::generated_module(16);
    let second_go = growth::generated_module(32);

    let warmup_mod = growth::generated_go_mod(48);
    let first_mod = growth::generated_go_mod(16);
    let second_mod = growth::generated_go_mod(32);

    let syntax_err_warmup = "package p\nfunc a( {\nfunc b( {\nfunc c( {\nfunc d( {\n";
    let syntax_err_first = "package p\nfunc a( {\n";
    let syntax_err_second = "package p\nfunc a( {\nfunc b( {\n";

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for &rel in &answered {
        let (path, warm, first, second) = if rel == Relation::SyntaxError {
            (
                "broken.go",
                syntax_err_warmup,
                syntax_err_first,
                syntax_err_second,
            )
        } else if matches!(rel, Relation::Entry | Relation::Mapping) {
            (
                "go.mod",
                warmup_mod.as_str(),
                first_mod.as_str(),
                second_mod.as_str(),
            )
        } else {
            (
                "reuse.go",
                warmup_go.as_str(),
                first_go.as_str(),
                second_go.as_str(),
            )
        };
        let (warm_rows, _, _) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            (path, warm),
            false,
        )?;
        let (first_rows, _, _) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            (path, first),
            false,
        )?;
        let (second_rows, fill_blocks, fill_retained) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            (path, second),
            true,
        )?;
        assert!(
            warm_rows > 0 && first_rows > 0 && second_rows > first_rows,
            "relation {rel:?} must emit strictly growing positive rows (warm={warm_rows}, first={first_rows}, second={second_rows})"
        );
        assert_eq!(
            fill_blocks, 0,
            "second file fill for {rel:?} allocated {fill_blocks} blocks (rows={second_rows})"
        );
        assert_eq!(
            fill_retained, 0,
            "second file fill for {rel:?} retained {fill_retained} bytes"
        );
    }

    check_non_reusing_negative_control(&mut reader, &mut symbols, &second_go)?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let source = growth::generated_module(40);
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(Relation::Function)
        .len();
    let (row_count, _, _) = fill_one_relation(
        &mut reader,
        &mut symbols,
        &mut sink,
        Relation::Function,
        ("columns.go", &source),
        false,
    )?;
    assert_eq!(row_count, 40, "expected 40 function rows");
    assert_eq!(
        sink.column_calls, expected_cols,
        "fill must push once per column ({expected_cols}), never once per row ({row_count})"
    );
    Ok(())
}

/// Asserts zero retained heap growth and linear total allocation scaling between small and large walks.
fn assert_leak_free_and_linear(
    before_small: &HeapStats,
    after_small: &HeapStats,
    before_large: &HeapStats,
    after_large: &HeapStats,
) {
    let leaked_bytes_small = after_small
        .curr_bytes
        .saturating_sub(before_small.curr_bytes);
    let leaked_blocks_small = after_small
        .curr_blocks
        .saturating_sub(before_small.curr_blocks);
    let leaked_bytes_large = after_large
        .curr_bytes
        .saturating_sub(before_large.curr_bytes);
    let leaked_blocks_large = after_large
        .curr_blocks
        .saturating_sub(before_large.curr_blocks);
    assert_eq!(
        leaked_bytes_small, 0,
        "small walk retained {leaked_bytes_small} bytes ({leaked_blocks_small} blocks)"
    );
    assert_eq!(
        leaked_bytes_large, 0,
        "large walk retained {leaked_bytes_large} bytes ({leaked_blocks_large} blocks)"
    );
    assert_eq!(
        leaked_blocks_small, 0,
        "small walk must retain zero heap blocks"
    );
    assert_eq!(
        leaked_blocks_large, 0,
        "large walk must retain zero heap blocks"
    );

    let small_blocks = after_small
        .total_blocks
        .saturating_sub(before_small.total_blocks);
    let large_blocks = after_large
        .total_blocks
        .saturating_sub(before_large.total_blocks);
    let small_bytes = after_small
        .total_bytes
        .saturating_sub(before_small.total_bytes);
    let large_bytes = after_large
        .total_bytes
        .saturating_sub(before_large.total_bytes);
    assert!(
        large_blocks <= small_blocks.saturating_mul(5).saturating_add(32),
        "allocation blocks grew super-linearly: small={small_blocks}, large={large_blocks}"
    );
    assert!(
        large_bytes <= small_bytes.saturating_mul(5).saturating_add(4096),
        "allocation bytes grew super-linearly: small={small_bytes}, large={large_bytes}"
    );
}

/// Maximum permitted syntax-only peak heap multiplier over a ~257 KB Go source module
/// (measured ~39.06x after Wave C2b-1b compact `Raw`/`Placed`/`Lexeme` layouts, drop-before-shape,
/// and high-water-mark scratch bounding; pinned at 49x with ~25% headroom, down from 132x).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 49;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB Go module.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = growth::generated_module(550);
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.go"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    }
    .map_err(|err| format!("go parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "go parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = growth::generated_module(550);
    let tiny_source = b"package main\nfunc main() { _ = 1 }\n";
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
    let mut heap_reads = 0_usize;
    let routing =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_naming_routing(
            SourcePath::from("routing.go"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        );
    assert_eq!(
        heap_reads, 0,
        "routing check must not perform heap measurements"
    );
    routing.map_err(|err| format!("go naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.go"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    }
    .map_err(|err| format!("go scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "go scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
    );
    Ok(())
}

/// Runs all DHAT paired parser comparison, column reuse, crossing, leak-freedom, and linear
/// allocation scaling checks.
pub(super) fn check_allocations(manifest_dir: &str) -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let fixtures_dir = Path::new(manifest_dir).join("tests/fixtures/allocation");
    let samples = allocation_samples(&fixtures_dir)?;
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    // End-of-process leak check: creating, exercising, and dropping a full provider + reader +
    // buffers must retain zero live blocks.
    let before_lifecycle = HeapStats::get();
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
        let walk = linked.as_ref().walk.as_ref();
        let answered = non_tree_answered(&linked);
        let small_source = growth::generated_module(16);
        let large_source = growth::generated_module(64);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.go", large_source.as_bytes()),
            ("warmup_small.go", small_source.as_bytes()),
            ("warmup_large2.go", large_source.as_bytes()),
            ("warmup_small2.go", small_source.as_bytes()),
        ] {
            let _: usize =
                walk_and_fill(&mut reader, &answered, &mut symbols, &mut sink, name, bytes)?;
        }

        let before_small = HeapStats::get();
        let small_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "small.go",
            small_source.as_bytes(),
        )?;
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.go",
            large_source.as_bytes(),
        )?;
        let after_large = HeapStats::get();

        assert!(
            small_rows > 0 && large_rows > small_rows,
            "walk_and_fill must produce positive rows scaling with input size"
        );
        assert_leak_free_and_linear(&before_small, &after_small, &before_large, &after_large);
    }
    let after_lifecycle = HeapStats::get();
    assert!(
        after_lifecycle.total_blocks > before_lifecycle.total_blocks,
        "lifecycle walk must perform non-zero measured allocations"
    );
    assert_eq!(
        after_lifecycle.curr_blocks,
        before_lifecycle.curr_blocks,
        "end-of-process leak detected: {} live blocks remained after dropping all provider state",
        after_lifecycle
            .curr_blocks
            .saturating_sub(before_lifecycle.curr_blocks)
    );

    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
    }
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}

/// Inputs and observations for a single batch visit.
struct Batch<'a> {
    /// Relations supported by this worker.
    answered: &'a [Relation],
    /// Reusable column storage.
    sink: &'a mut ColumnSink,
    /// Accumulated number of delivered rows.
    rows_written: &'a mut usize,
}
impl CheckFile for Batch<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            answered,
            sink,
            rows_written,
        } = self;

        for &rel in answered {
            sink.recycle();
            let demand =
                contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len());
            let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "allocation fill unexpectedly refused {rel:?}: {answer:?}"
            );
            *rows_written += sink.columns.first().map_or(0, Vec::len);
        }
    }
}

/// Inputs and observations for a single reuse visit.
struct Reuse<'a> {
    /// Reusable column storage.
    sink: &'a mut ColumnSink,
    /// The requested relation.
    rel: Relation,
    /// Columns requested for this read.
    demand: &'a Demand,
    /// Whether to record allocator counters.
    measure: bool,
    /// Delivered row count.
    rows: &'a mut usize,
    /// Allocations made within the fill.
    fill_blocks: &'a mut u64,
    /// Live bytes after the fill.
    fill_retained: &'a mut usize,
}
impl CheckFile for Reuse<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            sink,
            rel,
            demand,
            measure,
            rows,
            fill_blocks,
            fill_retained,
        } = self;

        sink.recycle();
        let before = HeapStats::get();
        let answer = super::tables_fake::fill(facts, rel, demand, file.fact_words, sink);
        let after = HeapStats::get();
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "column reuse requires a complete answer for {rel:?}: {answer:?}"
        );
        if measure {
            *fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
            *fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
        }
        *rows = sink.columns.first().map_or(0, Vec::len);
    }
}

/// Inputs and observations for a single negative visit.
struct Negative<'a> {
    /// Columns requested for this read.
    demand: &'a Demand,
    /// Allocations in the fresh-column control.
    control_blocks: &'a mut u64,
    /// Rows returned by the control.
    control_rows: &'a mut usize,
}
impl CheckFile for Negative<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            demand,
            control_blocks,
            control_rows,
        } = self;

        let mut non_reusing = NonReusingSink::default();
        let before = HeapStats::get();
        let answer = super::tables_fake::fill(
            facts,
            Relation::Function,
            demand,
            file.fact_words,
            &mut non_reusing,
        );
        let after = HeapStats::get();
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "negative control fill must answer: {answer:?}"
        );
        *control_blocks = after.total_blocks.saturating_sub(before.total_blocks);
        *control_rows = non_reusing.columns.first().map_or(0, Vec::len);
    }
}
