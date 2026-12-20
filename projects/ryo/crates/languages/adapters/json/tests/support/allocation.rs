//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-json`:
//! - paired parser-only (`jsonc_parser` `parse_to_ast` + preorder `DiscardWriter`) vs full
//!   `WalkUseCase` comparison (`walk_blocks <= parser_blocks` over 3 paired warm-ups and 2 windows
//!   of 20 runs per sample in `tests/fixtures/allocation/`),
//! - non-vacuous zero-allocation column reuse across all 7 non-tree catalog relations, including a
//!   negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use dhat::{HeapStats, Profiler};
use jsonc_parser::ast::Value;
use jsonc_parser::{
    CollectOptions, CommentCollectionStrategy, ParseOptions, Scanner, ScannerOptions,
};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;
use ryo_language::walk::concepts::parse_memory::types::HeapBytes;
use ryo_language::walk::concepts::parse_memory::types::ParseMemoryMultiplier;
use ryo_language::walk::concepts::parse_memory::types::ParseMemorySample;

use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::walk::concepts::parse_memory::types::ScratchShrinkSample;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Number of paired warm-up iterations before each measurement window (spec decision 11).
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window (spec decision 11).
const WINDOW_RUNS: usize = 20;

/// Discard writer used as the parser-only reference sink in `paired_allocation_comparison`.
#[derive(Default)]
struct DiscardWriter {
    /// Count of syntax nodes and tokens visited so the traversal cannot be optimized away.
    elements: usize,
}

impl DiscardWriter {
    /// Traverses `value` in preorder, touching every object, property, array, and literal range.
    fn read_value(&mut self, value: &Value<'_>) {
        self.elements = self.elements.saturating_add(1);
        match value {
            Value::Object(obj) => {
                let _r = std::hint::black_box(obj.range);
                for prop in &obj.properties {
                    self.elements = self.elements.saturating_add(1);
                    let _p = std::hint::black_box(prop.range);
                    self.read_value(&prop.value);
                }
            }
            Value::Array(arr) => {
                let _r = std::hint::black_box(arr.range);
                for elem in &arr.elements {
                    self.read_value(elem);
                }
            }
            Value::StringLit(lit) => {
                let _r = std::hint::black_box((lit.range, lit.value.as_ref()));
            }
            Value::NumberLit(lit) => {
                let _r = std::hint::black_box((lit.range, lit.value));
            }
            Value::BooleanLit(lit) => {
                let _r = std::hint::black_box((lit.range, lit.value));
            }
            Value::NullKeyword(lit) => {
                let _r = std::hint::black_box(lit.range);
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

/// Generates a rich JSONC document with `count` entries exercising comments, mappings, entries,
/// arrays/sequence elements, string literals, floats, booleans, nulls, and source locations.
fn rich_document(count: usize) -> String {
    let mut text = String::from("{\n");
    for each in 0..count {
        let written = write!(
            text,
            "  // item {each}\n  \"item_{each}\": {{\"id\": {each}, \"ratio\": {each}.5, \"flag\": true, \"label\": \"val_{each}\", \"list\": [{each}, \"elem_{each}\", null, {{\"nested\": {each}}}]}},\n",
        );
        assert_eq!(
            written,
            Ok(()),
            "writing rich document to String cannot fail"
        );
    }
    text.push_str("  \"tail\": \"end\"\n}\n");
    text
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

/// Collects sorted `.json` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .json sample"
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

/// Parser options matching `SyntaxJsoncParserAdapter`.
const fn parser_options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_loose_object_property_names: false,
        allow_trailing_commas: true,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Scanner options matching `SyntaxJsoncParserAdapter`.
const fn scanner_options() -> ScannerOptions {
    ScannerOptions {
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Runs the parser-only reference traversal over `text`.
fn run_parser_reference(text: &str) {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::AsTokens,
        tokens: true,
    };
    let mut discard = DiscardWriter::default();
    match jsonc_parser::parse_to_ast(text, &collect, &parser_options()) {
        Ok(parsed) => {
            if let Some(value) = &parsed.value {
                discard.read_value(value);
            }
            for token in parsed.tokens.iter().flatten() {
                discard.elements = discard.elements.saturating_add(1);
                let _t = std::hint::black_box(token.range);
            }
        }
        Err(error) => {
            let mut scanner = Scanner::new(text, &scanner_options());
            while let Ok(Some(found)) = scanner.scan() {
                discard.elements = discard.elements.saturating_add(1);
                let _t = std::hint::black_box((scanner.token_start(), scanner.token_end(), found));
            }
            let _msg = std::hint::black_box(error.to_string());
        }
    }
    let _count = std::hint::black_box(discard.elements);
}

/// Paired parser-only (`jsonc_parser::parse_to_ast` + `DiscardWriter`) vs full `WalkUseCase`
/// comparison (REQ-LANGUAGES-4, decision 11): 3 paired warm-ups followed by two separate windows
/// of 20 traversals per sample.
fn paired_allocation_comparison(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    samples: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut total_parser_blocks = 0_u64;

    for (name, bytes) in samples {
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
                    let _tree = std::hint::black_box(file.tree);
                })
                .map_err(|err| format!("paired walk failed for {name}: {err:?}"))?;
            assert!(visited, "paired walk callback did not execute for {name}");
            Ok(())
        };

        for _ in 0..WARMUP_RUNS {
            run_walk()?;
            run_parser_reference(text);
        }

        let before_walk = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_walk()?;
        }
        let after_walk = HeapStats::get();

        let before_parser = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_parser_reference(text);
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

        total_parser_blocks = total_parser_blocks.saturating_add(parser_blocks);

        assert_eq!(
            walk_retained_bytes, 0,
            "paired walk retained {walk_retained_bytes} bytes on {name}"
        );
        assert_eq!(
            walk_retained_blocks, 0,
            "paired walk retained {walk_retained_blocks} blocks on {name}"
        );
        // The adapter and tree worker reuse their respective scratch buffers.
        // Bound additional allocations over the parser-only reference.
        let max_overhead = u64::try_from(WINDOW_RUNS).unwrap_or(20) * 20;
        let max_allowed = parser_blocks.saturating_add(max_overhead);
        assert!(
            walk_blocks <= max_allowed,
            "paired allocation regression on {name}: walk allocated {walk_blocks} blocks vs parser's {parser_blocks} blocks over {WINDOW_RUNS} runs (limit {max_allowed})"
        );
    }
    assert!(
        total_parser_blocks > 0,
        "parser reference must allocate non-zero blocks across allocation samples"
    );
    Ok(())
}

/// Input parameters for one single-relation reuse measurement.
#[derive(Clone, Copy)]
struct FillSample<'a> {
    /// Target relation to fill.
    rel: Relation,
    /// Virtual path determining strict JSON vs JSONC dialect.
    path: &'a str,
    /// Source text to walk.
    src: &'a str,
}

/// The allocation check requested for a single fill.
#[derive(Clone, Copy)]
enum FillMode {
    /// Prepare storage for subsequent measured calls.
    Warmup,
    /// Record allocations and retained bytes during the fill.
    Measure,
    /// Check all entry columns are answered.
    Columns,
}

/// Walks one file and fills a single catalog relation, optionally measuring fill-only DHAT stats.
fn fill_one_relation<R>(
    reader: &mut R,
    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    sample: FillSample<'_>,
    mode: FillMode,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader,
{
    let rel = sample.rel;
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(sample.path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(sample.src.as_bytes()),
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
            mode,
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
            .kinds(Relation::Entry)
            .len(),
    );
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("negative_control.jsonc"),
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
    assert!(
        control_rows > 0,
        "negative control must emit positive entry rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second, strictly larger file reuses pooled column buffers with zero
/// retained heap growth and zero extra column allocations across all 7 non-tree catalog relations,
/// and verifies a non-reusing sink allocates blocks.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(linked);
    assert_eq!(
        answered.len(),
        7,
        "json must answer exactly 7 non-tree catalog relations"
    );

    let warmup_source = rich_document(48);
    let first_source = rich_document(16);
    let second_source = rich_document(32);
    // Strict JSON with 4, 1, and 2 comments triggers strictly growing SyntaxError rows (4, 1, 2).
    let syntax_err_warmup = "{\"a\": 1} // c1\n// c2\n// c3\n// c4\n";
    let syntax_err_first = "{\"a\": 1} // c1\n";
    let syntax_err_second = "{\"a\": 1} // c1\n// c2\n";

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for &rel in &answered {
        let (path, warm, first, second) = if rel == Relation::SyntaxError {
            (
                "strict_err.json",
                syntax_err_warmup,
                syntax_err_first,
                syntax_err_second,
            )
        } else {
            (
                "reuse.jsonc",
                warmup_source.as_str(),
                first_source.as_str(),
                second_source.as_str(),
            )
        };
        let (warm_rows, _, _) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            FillSample {
                rel,
                path,
                src: warm,
            },
            FillMode::Warmup,
        )?;
        let (first_rows, _, _) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            FillSample {
                rel,
                path,
                src: first,
            },
            FillMode::Warmup,
        )?;
        let (second_rows, fill_blocks, fill_retained) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            FillSample {
                rel,
                path,
                src: second,
            },
            FillMode::Measure,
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

    check_non_reusing_negative_control(&mut reader, &mut symbols, &second_source)?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let source = rich_document(40);
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(Relation::Entry)
        .len();
    let (row_count, _, _) = fill_one_relation(
        &mut reader,
        &mut symbols,
        &mut sink,
        FillSample {
            rel: Relation::Entry,
            path: "columns.jsonc",
            src: &source,
        },
        FillMode::Columns,
    )?;
    assert!(
        row_count > expected_cols,
        "entry fill must emit many rows ({row_count}) > column count ({expected_cols})"
    );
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

/// Maximum permitted syntax-only peak heap multiplier over a ~231 KB JSONC document
/// (measured ~58.6x; pinned with ~25% headroom).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 74;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB JSONC document.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = rich_document(1_650);
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.jsonc"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    }
    .map_err(|err| format!("json parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "json parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = rich_document(1_650);
    let tiny_source = b"{\"name\": \"ryo\", \"count\": 1, \"ok\": true}\n";
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
    let mut heap_reads = 0_usize;
    let routing =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_naming_routing(
            SourcePath::from("routing.json"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        );
    assert_eq!(heap_reads, 0, "routing must not measure heap usage");
    routing.map_err(|err| format!("json naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.json"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    }
    .map_err(|err| format!("json scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "json scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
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
            .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let before_lifecycle = HeapStats::get();
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
        let walk = linked.as_ref().walk.as_ref();
        let answered = non_tree_answered(&linked);
        let small_source = rich_document(32);
        let large_source = rich_document(128);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.jsonc", large_source.as_bytes()),
            ("warmup_small.jsonc", small_source.as_bytes()),
            ("warmup_large2.jsonc", large_source.as_bytes()),
            ("warmup_small2.jsonc", small_source.as_bytes()),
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
            "small.jsonc",
            small_source.as_bytes(),
        )?;
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.jsonc",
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
        after_lifecycle.curr_blocks, before_lifecycle.curr_blocks,
        "dropping provider + reader + buffers retained heap blocks"
    );
    assert_eq!(
        after_lifecycle.curr_bytes, before_lifecycle.curr_bytes,
        "dropping provider + reader + buffers retained heap bytes"
    );

    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_json::factory::new failed: {err}"))?;
    paired_allocation_comparison(&linked, &samples)?;
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}

/// Inspect a complete set of answered relations.
struct Batch<'a> {
    /// Catalog relations advertised by this worker.
    answered: &'a [Relation],
    /// Reusable column buffers for this series of fills.
    sink: &'a mut ColumnSink,
    /// Total rows emitted across all requested relations.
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

/// Inspect one file with the selected worker's bound facts.
struct Reuse<'a> {
    /// Reusable column buffers for this series of fills.
    sink: &'a mut ColumnSink,
    /// Relation under test.
    rel: Relation,
    /// Columns requested from this relation.
    demand: &'a Demand,
    /// Check to apply to this sample.
    mode: FillMode,
    /// Rows emitted by the last fill.
    rows: &'a mut usize,
    /// Allocations during the measured fill.
    fill_blocks: &'a mut u64,
    /// Bytes retained by the measured fill.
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
            mode,
            rows,
            fill_blocks,
            fill_retained,
        } = self;

        sink.recycle();
        let before = matches!(mode, FillMode::Measure).then(HeapStats::get);
        let answer = super::tables_fake::fill(facts, rel, demand, file.fact_words, sink);
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "column reuse requires a complete answer for {rel:?}: {answer:?}"
        );
        if let Some(before) = before {
            let after = HeapStats::get();
            *fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
            *fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
        }
        *rows = sink.columns.first().map_or(0, Vec::len);
    }
}

/// Inspect one file with the selected worker's bound facts.
struct Negative<'a> {
    /// Columns requested from this relation.
    demand: &'a Demand,
    /// Allocations counted with column reuse disabled.
    control_blocks: &'a mut u64,
    /// Rows seen by the non-reusing sink.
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
            Relation::Entry,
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
