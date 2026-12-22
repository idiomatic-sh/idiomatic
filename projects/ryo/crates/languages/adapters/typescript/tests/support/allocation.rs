//! DHAT heap allocation, paired parser-only comparison, leak-freedom, linear scaling,
//! column-crossing, and non-vacuous zero-allocation reuse proofs for `idiomatic-sh-ryo-typescript`.
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::{contract, growth};
use dhat::{HeapStats, Profiler};
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;
use ryo_language::Demand;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::FillExtent;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;

use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::FileId;
use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;

use ryo_language::walk::concepts::parse_memory::types::HeapBytes;
use ryo_language::walk::concepts::parse_memory::types::ParseMemoryMultiplier;
use ryo_language::walk::concepts::parse_memory::types::ParseMemorySample;
use ryo_language::walk::concepts::parse_memory::types::ScratchShrinkSample;
use std::path::{Path, PathBuf};

/// Number of paired warm-up iterations before each measurement window.
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window.
const WINDOW_RUNS: usize = 20;

/// Discard visitor used as the parser-only reference sink in `paired_allocation_comparison`.
#[derive(Default)]
struct DiscardVisitor {
    /// Count of AST nodes visited so traversal cannot be optimized away.
    elements: usize,
}

impl<'a> Visit<'a> for DiscardVisitor {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        self.elements = self.elements.saturating_add(1);
        let _seen = std::hint::black_box(kind);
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

/// Collects sorted `.ts` sample files from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry.map_err(|err| format!("read entry: {err}"))?.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("ts") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .ts sample"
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
            fills: FillDemand::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    let mut rows_written = 0_usize;
    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        AllRows {
            called: &mut called,
            rows_written: &mut rows_written,
            sink,
            answered,
        },
    )
    .map_err(|err| format!("walk_and_fill failed on {path}: {err:?}"))?;
    assert!(called, "walk_and_fill callback did not run for {path}");
    Ok(rows_written)
}

/// Reusable per-file walk buffers for single-relation column reuse probes.
struct ReuseBuffers {
    /// Reusable symbol table arena.
    symbols: Symbols,
    /// Reusable column buffer pool.
    sink: ColumnSink,
}
impl ReuseBuffers {
    /// Open the worker buffers once outside the measurement loop.
    fn new() -> Self {
        Self {
            symbols: Symbols::default(),
            sink: ColumnSink::default(),
        }
    }
}

/// Target file and measurement configuration for a single reuse probe.
#[derive(Clone, Copy)]
struct ProbeFile<'a> {
    /// Logical path for the walked file.
    path: &'a str,
    /// Distinct file identifier.
    file_id: FileId,
    /// Source bytes to walk.
    src: &'a str,
    /// Whether to record DHAT fill stats and assert pointer+capacity reuse.
    measure: bool,
}

/// Independent expectation for which readers need facts from the live program.
const fn expected_fill_demand(rel: Relation) -> FillDemand {
    if matches!(
        rel,
        Relation::BindingRead
            | Relation::BindingUse
            | Relation::Resolves
            | Relation::SyntaxError
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::PatternSyntax
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::SourceLocation
    ) {
        FillDemand::Wanted
    } else {
        FillDemand::Unwanted
    }
}

/// Snapshots the top `width` recycled spare column buffers' `(ptr, capacity)`.
fn pooled_column_ptrs(sink: &ColumnSink, width: usize) -> Vec<(*const CellWord, usize)> {
    sink.pool
        .iter()
        .rev()
        .take(width)
        .map(|buf| (buf.as_ptr(), buf.capacity()))
        .collect()
}

/// Checks whether `sink.columns` reused the exact `pooled` `(ptr, capacity)` buffers.
fn columns_matched_pool(
    sink: &ColumnSink,
    pooled: &[(*const CellWord, usize)],
    width: usize,
) -> bool {
    let emitted: Vec<(*const CellWord, usize)> = sink
        .columns
        .iter()
        .map(|buf| (buf.as_ptr(), buf.capacity()))
        .collect();
    pooled.len() == width && emitted == pooled
}

/// Walks one distinct file and fills `rel`, measuring both cold first fill and (for analysis-dependent
/// relations) warm second fill on the same file, plus column buffer pointer+capacity reuse.
fn fill_one_relation<R>(
    reader: &mut R,
    bufs: &mut ReuseBuffers,
    rel: Relation,
    probe: ProbeFile<'_>,
) -> Result<(usize, u64, usize, bool), String>
where
    R: NumberedReader,
{
    let width = ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len();
    let demand = contract::all_columns(width);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(probe.path),
            file: probe.file_id,
            source: ByteSlice::from(probe.src.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: expected_fill_demand(rel),
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    let mut rows = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;
    let mut columns_reused = false;
    super::tables_fake::check_file(
        reader,
        visit,
        &mut bufs.symbols,
        Reuse {
            called: &mut called,
            rows: &mut rows,
            fill_blocks: &mut fill_blocks,
            fill_retained: &mut fill_retained,
            columns_reused: &mut columns_reused,
            sink: &mut bufs.sink,
            rel,
            width,
            probe,
            demand,
        },
    )
    .map_err(|err| format!("reuse visit failed for {rel:?} ({}): {err:?}", probe.path))?;
    assert!(called, "reuse visit callback did not run for {rel:?}");
    Ok((rows, fill_blocks, fill_retained, columns_reused))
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
            path: SourcePath::from("control.ts"),
            file: FileId::from(7_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut control_called = false;
    let mut control_blocks = 0_u64;
    let mut control_rows = 0_usize;
    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        ColumnCheck::NegativeControl {
            control_called: &mut control_called,
            control_blocks: &mut control_blocks,
            control_rows: &mut control_rows,
            demand,
        },
    )
    .map_err(|err| format!("negative control visit failed: {err:?}"))?;
    assert!(control_called, "negative control callback did not run");
    assert!(
        control_rows > 0,
        "negative control should emit positive function rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second distinct file reuses pooled column buffers with zero retained
/// heap growth and zero extra column allocations across all 31 non-tree catalog relations,
/// plus a negative control with a non-reusing sink.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(linked);
    assert_eq!(
        answered.len(),
        31,
        "TypeScript walk must answer 31 non-tree catalog relations"
    );

    let warmup_source = growth::generated_module(48);
    let first_source = growth::generated_module(16);
    let second_source = growth::generated_module(32);
    let syntax_err_warmup = "function a( { function b( { function c( { function d( {";
    let syntax_err_first = "function a( {";
    let syntax_err_second = "function a( { function b( {";

    let mut reader = walk.open();
    let mut bufs = ReuseBuffers::new();

    for &rel in &answered {
        assert_eq!(
            walk.fill_demand(rel),
            expected_fill_demand(rel),
            "analysis requirement for {rel:?}"
        );
        let (warm, first, second) = if rel == Relation::SyntaxError {
            (syntax_err_warmup, syntax_err_first, syntax_err_second)
        } else {
            (
                warmup_source.as_str(),
                first_source.as_str(),
                second_source.as_str(),
            )
        };
        let (warm_rows, _, _, _) = fill_one_relation(
            &mut reader,
            &mut bufs,
            rel,
            ProbeFile {
                path: "warm.ts",
                file_id: FileId::from(0_u32),
                src: warm,
                measure: false,
            },
        )?;
        let (first_rows, _, _, _) = fill_one_relation(
            &mut reader,
            &mut bufs,
            rel,
            ProbeFile {
                path: "first.ts",
                file_id: FileId::from(1_u32),
                src: first,
                measure: false,
            },
        )?;
        let (second_rows, fill_blocks, fill_retained, columns_reused) = fill_one_relation(
            &mut reader,
            &mut bufs,
            rel,
            ProbeFile {
                path: "second.ts",
                file_id: FileId::from(2_u32),
                src: second,
                measure: true,
            },
        )?;
        assert!(
            warm_rows > 0 && first_rows > 0 && second_rows >= first_rows,
            "relation {rel:?} must emit positive rows (warm={warm_rows}, first={first_rows}, second={second_rows})"
        );
        assert!(
            columns_reused,
            "second file fill for {rel:?} must reuse pooled column buffers without reallocating"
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

    check_non_reusing_negative_control(&mut reader, &mut bufs.symbols, &second_source)?;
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
    let demand = contract::all_columns(expected_cols);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("columns.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    super::tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        ColumnCheck::Columns {
            called: &mut called,
            sink: &mut sink,
            demand,
        },
    )
    .map_err(|err| format!("column crossing check failed: {err:?}"))?;
    assert!(called, "column crossing callback did not run");
    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert!(
        row_count >= 40,
        "expected at least 40 function rows, got {row_count}"
    );
    assert_eq!(
        sink.column_calls, expected_cols,
        "fill must push once per column ({expected_cols}), never once per row ({row_count})"
    );
    Ok(())
}

/// Compares Oxc parser and AST traversal allocations against `ryo_typescript` walk
/// over paired warm-ups and measurement windows on `tests/fixtures/allocation/*.ts`.
fn paired_allocation_comparison(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    samples: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();

    for (name, bytes) in samples {
        let text = std::str::from_utf8(bytes)
            .map_err(|err| format!("sample {name} is not utf-8: {err}"))?;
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
                    let _tree = std::hint::black_box(file.tree);
                })
                .map_err(|err| format!("paired walk failed for {name}: {err:?}"))?;
            assert!(visited, "paired walk callback did not execute for {name}");
            Ok(())
        };

        let run_parser = || {
            let allocator = Allocator::default();
            let parsed = Parser::new(&allocator, text, SourceType::ts())
                .with_options(ParseOptions {
                    preserve_parens: false,
                    ..ParseOptions::default()
                })
                .with_config(TokensParserConfig)
                .parse();
            let mut discard = DiscardVisitor::default();
            walk::walk_program(&mut discard, &parsed.program);
            assert!(
                discard.elements > 0,
                "parser reference traversal visited 0 elements for {name}"
            );
        };

        for _ in 0..WARMUP_RUNS {
            run_walk()?;
            run_parser();
        }

        let before_walk = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_walk()?;
        }
        let after_walk = HeapStats::get();

        let before_parser = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_parser();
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
        assert!(
            parser_blocks > 0,
            "parser reference must allocate non-zero blocks on {name}"
        );
        // Oxc scratch and tree staging buffers survive each visit. Bound the
        // remaining allocation overhead and reject any retained bytes or blocks.
        let max_allowed = parser_blocks
            .saturating_add(u64::try_from(WINDOW_RUNS).unwrap_or(20).saturating_mul(14));
        assert!(
            walk_blocks <= max_allowed,
            "paired allocation regression on {name}: walk allocated {walk_blocks} blocks vs parser's {parser_blocks} blocks over {WINDOW_RUNS} runs (limit {max_allowed})"
        );
    }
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

/// Maximum permitted syntax-only peak heap multiplier over a ~276 KB TypeScript module
/// (measured ~80.83x after Wave C2b-1 diagnostics-only `oxc_semantic`, compact flat arena,
/// and drop-before-write; pinned at 100x with ~24% headroom, down from 350x).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 100;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB TypeScript file.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = growth::generated_module(580);
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.ts"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    }
    .map_err(|err| format!("typescript parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "typescript parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = growth::generated_module(580);
    let tiny_source = b"export function add(a: number, b: number): number { return a + b; }\n";
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
    ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
        HeapBytes::from(0_usize)
    })
    .check_naming_routing(
        SourcePath::from("routing.ts"),
        SourcePath::from("routing.unknown"),
        ByteSlice::from(tiny_source.as_slice()),
    )
    .map_err(|err| format!("typescript naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.ts"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    }
    .map_err(|err| format!("typescript scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "typescript scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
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
            .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let before_lifecycle = HeapStats::get();
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
        let walk = linked.as_ref().walk.as_ref();
        let answered = non_tree_answered(&linked);
        let small_source = growth::generated_module(32);
        let large_source = growth::generated_module(128);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.ts", large_source.as_bytes()),
            ("warmup_small.ts", small_source.as_bytes()),
            ("warmup_large2.ts", large_source.as_bytes()),
            ("warmup_small2.ts", small_source.as_bytes()),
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
            "small.ts",
            small_source.as_bytes(),
        )?;
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.ts",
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
            .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
    }
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}

/// Inspect one accepted file and its selected relation readers.
struct AllRows<'a> {
    /// Whether the visit lent a file.
    called: &'a mut bool,
    /// Rows emitted during the visit.
    rows_written: &'a mut usize,
    /// Reusable output columns.
    sink: &'a mut ColumnSink,
    /// Relations advertised by this worker.
    answered: &'a [Relation],
}
impl CheckFile for AllRows<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            called,
            rows_written,
            sink,
            answered,
        } = self;
        *called = true;
        for &rel in answered {
            sink.recycle();
            let demand =
                contract::all_columns(ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len());
            let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            assert!(
                answer == FactAnswer::Answered(FillExtent::Asked),
                "walk_and_fill for {rel:?} must answer: {answer:?}"
            );
            let rows = sink.columns.first().map_or(0, Vec::len);
            *rows_written = rows_written.saturating_add(rows);
        }
    }
}

/// Inspect one accepted file and its selected relation readers.
struct Reuse<'a> {
    /// Whether the visit lent a file.
    called: &'a mut bool,
    /// Rows returned by the measured fill.
    rows: &'a mut usize,
    /// Allocations during the measured fill.
    fill_blocks: &'a mut u64,
    /// Storage retained after the measured fill.
    fill_retained: &'a mut usize,
    /// Whether the original column buffers were reused.
    columns_reused: &'a mut bool,
    /// Reusable output columns.
    sink: &'a mut ColumnSink,
    /// Relation under measurement.
    rel: Relation,
    /// Expected number of output columns.
    width: usize,
    /// Input selected for the measured visit.
    probe: ProbeFile<'a>,
    /// Columns requested from the reader.
    demand: Demand,
}
impl CheckFile for Reuse<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            called,
            rows,
            fill_blocks,
            fill_retained,
            columns_reused,
            sink,
            rel,
            width,
            probe,
            demand,
        } = self;
        *called = true;
        sink.recycle();
        let pooled = pooled_column_ptrs(sink, width);
        let before = HeapStats::get();
        let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
        let after = HeapStats::get();
        assert!(
            answer == FactAnswer::Answered(FillExtent::Asked),
            "column reuse fill did not answer {rel:?}: {answer:?}"
        );
        let cold_reused = columns_matched_pool(sink, &pooled, width);
        *rows = sink.columns.first().map_or(0, Vec::len);
        if probe.measure && expected_fill_demand(rel) == FillDemand::Wanted {
            // The walk prepared semantics and flow. A first fill may still build
            // indexes or parse patterns. Measure reuse on the second fill.
            sink.recycle();
            let warm_pooled = pooled_column_ptrs(sink, width);
            let before_warm = HeapStats::get();
            let warm_answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            let after_warm = HeapStats::get();
            assert!(
                warm_answer == FactAnswer::Answered(FillExtent::Asked),
                "warm reuse fill did not answer {rel:?}: {warm_answer:?}"
            );
            *columns_reused = cold_reused && columns_matched_pool(sink, &warm_pooled, width);
            *fill_blocks = after_warm
                .total_blocks
                .saturating_sub(before_warm.total_blocks);
            *fill_retained = after_warm.curr_bytes.saturating_sub(before_warm.curr_bytes);
        } else {
            *columns_reused = cold_reused;
            if probe.measure {
                *fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                *fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
            }
        }
    }
}

/// Inspect one accepted file and its selected relation readers.
enum ColumnCheck<'a> {
    /// Exercise the non-reusing control.
    NegativeControl {
        /// Whether the control visit ran.
        control_called: &'a mut bool,
        /// Allocation count with a fresh sink.
        control_blocks: &'a mut u64,
        /// Rows returned by the control visit.
        control_rows: &'a mut usize,
        /// Columns requested from the reader.
        demand: Demand,
    },
    /// Exercise the ordinary column pool.
    Columns {
        /// Whether the visit lent a file.
        called: &'a mut bool,
        /// Reusable output columns.
        sink: &'a mut ColumnSink,
        /// Columns requested from the reader.
        demand: Demand,
    },
}
impl CheckFile for ColumnCheck<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        match self {
            Self::NegativeControl {
                control_called,
                control_blocks,
                control_rows,
                demand,
            } => {
                *control_called = true;
                let mut non_reusing = NonReusingSink::default();
                let before = HeapStats::get();
                let answer = super::tables_fake::fill(
                    facts,
                    Relation::Function,
                    &demand,
                    file.fact_words,
                    &mut non_reusing,
                );
                let after = HeapStats::get();
                assert!(
                    answer == FactAnswer::Answered(FillExtent::Asked),
                    "negative control fill must answer: {answer:?}"
                );
                *control_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                *control_rows = non_reusing.columns.first().map_or(0, Vec::len);
            }
            Self::Columns {
                called,
                sink,
                demand,
            } => {
                *called = true;
                sink.recycle();
                let answer = super::tables_fake::fill(
                    facts,
                    Relation::Function,
                    &demand,
                    file.fact_words,
                    sink,
                );
                assert!(
                    answer == FactAnswer::Answered(FillExtent::Asked),
                    "column crossing fill must answer: {answer:?}"
                );
            }
        }
    }
}
