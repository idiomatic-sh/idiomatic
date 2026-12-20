//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-rust`:
//! - paired parser-only (`ra_ap_syntax` `read_tree` with a discard writer) vs full `WalkUseCase`
//!   comparison (`walk_blocks <= parser_blocks` over 3 paired warm-ups and 2 windows of 20 runs),
//! - non-vacuous zero-allocation column reuse across all 21 non-tree catalog relations plus
//!   `mention`, including a negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::{contract, growth};
use dhat::{HeapStats, Profiler};
use ra_ap_syntax::{Edition, NodeOrToken, SourceFile, SyntaxNode};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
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
    /// Traverses `node` in preorder, touching every node and token span and kind.
    fn read_tree(&mut self, node: &SyntaxNode) {
        self.elements = self.elements.saturating_add(1);
        let _node = std::hint::black_box((node.kind(), node.text_range()));
        for child in node.children_with_tokens() {
            match child {
                NodeOrToken::Node(inner) => self.read_tree(&inner),
                NodeOrToken::Token(token) => {
                    self.elements = self.elements.saturating_add(1);
                    let _token = std::hint::black_box((token.kind(), token.text_range()));
                }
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

/// Generates a rich Rust source file with `count` blocks exercising every non-tree catalog
/// relation (except syntax error, tested separately) plus the named `mention` relation.
fn rich_module(count: usize) -> String {
    let mut text = String::new();
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "// item {each}\nuse std::fmt::Debug as Debug{each};\n\n#[derive(Debug)]\n#[allow(dead_code)]\npub trait Trait{each}: Debug{each} {{\n    fn req(&self) -> u64;\n}}\n\npub struct Item{each} {{\n    pub value: u64,\n}}\n\nimpl Trait{each} for Item{each} {{\n    fn req(&self) -> u64 {{\n        self.value\n    }}\n}}\n\npub fn function_{each}(input: &Item{each}) -> u64 {{\n    let mut doubled: u64 = input.value * 2;\n    doubled = doubled + 1;\n    let label: &str = \"item_{each}\";\n    let _ = (label, format!(\"{{}}\", alpha_{each}));\n    if doubled > {each} {{\n        function_{prev}(&Item{prev} {{ value: doubled }})\n    }} else {{\n        doubled\n    }}\n}}\n",
        );
        assert_eq!(written, Ok(()), "writing rich module to String cannot fail");
        text.push_str("const _: (&str, &str) = (\"a\\nb\", r\"c\r\nd\");\n");
    }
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

/// Collects sorted `.rs` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .rs sample"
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

/// Paired parser-only (`ra_ap_syntax` `SourceFile::parse` + preorder `read_tree` into
/// `DiscardWriter`) vs full `WalkUseCase` comparison (REQ-LANGUAGES-4, decision 11):
/// 3 paired warm-ups followed by two separate windows of 20 traversals per sample.
fn paired_allocation_comparison(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    samples: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();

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

        let run_parser = || {
            let parsed = SourceFile::parse(text, Edition::CURRENT);
            let mut discard = DiscardWriter::default();
            discard.read_tree(&parsed.syntax_node());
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
        assert!(
            walk_blocks <= parser_blocks,
            "paired allocation regression on {name}: walk allocated {walk_blocks} blocks vs parser's {parser_blocks} blocks over {WINDOW_RUNS} runs"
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
    src: &str,
    measure: bool,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("reuse.rs"),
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
        Reuse::Catalog {
            sink,
            measure,
            rows: &mut rows,
            fill_blocks: &mut fill_blocks,
            fill_retained: &mut fill_retained,
            rel,
            demand,
        },
    )
    .map_err(|err| format!("reuse visit failed for {rel:?}: {err:?}"))?;

    Ok((rows, fill_blocks, fill_retained))
}

/// Walks one file and fills Rust's named `mention` relation, optionally measuring fill-only DHAT stats.
fn fill_one_mention<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    named: &[&FileRelation],
    src: &str,
    measure: bool,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader,
{
    let walk_req = WalkRequest {
        path: SourcePath::from("reuse_mention.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(src.as_bytes()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };

    let mut rows = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;
    let mut columns_reused = false;
    super::tables_fake::check_file(
        reader,
        visit,
        symbols,
        Reuse::Mentions {
            sink,
            measure,
            rows: &mut rows,
            fill_blocks: &mut fill_blocks,
            fill_retained: &mut fill_retained,
            named,
            columns_reused: &mut columns_reused,
        },
    )
    .map_err(|err| format!("mention reuse visit failed: {err:?}"))?;

    if measure {
        assert!(
            columns_reused,
            "mention fill must reuse every pooled column buffer without reallocating"
        );
    }
    Ok((rows, fill_blocks, fill_retained))
}

/// Verifies zero-allocation column reuse for Rust's named `mention` relation.
fn check_mention_reuse<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    named: &[&FileRelation],
    sources: (&str, &str, &str),
) -> Result<(), String>
where
    R: NumberedReader,
{
    let (warm_m, _, _) = fill_one_mention(reader, symbols, sink, named, sources.0, false)?;
    let (first_m, _, _) = fill_one_mention(reader, symbols, sink, named, sources.1, false)?;
    let (second_m, mention_blocks, mention_retained) =
        fill_one_mention(reader, symbols, sink, named, sources.2, true)?;
    assert!(
        warm_m > 0 && first_m > 0 && second_m > first_m,
        "mention must emit strictly growing positive rows (warm={warm_m}, first={first_m}, second={second_m})"
    );
    // `Fillers::named` returns `Vec<Result<FileRows, WalkError>>` (at most 1 allocation for the
    // return Vec); zero column buffers are allocated (verified by pointer+capacity identity above).
    assert!(
        mention_blocks <= 1,
        "second file mention fill allocated {mention_blocks} blocks (expected at most 1 for the return Vec)"
    );
    assert_eq!(
        mention_retained, 0,
        "second file mention fill retained {mention_retained} bytes"
    );
    Ok(())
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
            path: SourcePath::from("negative_control.rs"),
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
        FunctionCheck::Negative {
            demand,
            control_rows: &mut control_rows,
            control_blocks: &mut control_blocks,
        },
    )
    .map_err(|err| format!("negative control visit failed: {err:?}"))?;

    assert_eq!(
        control_rows, 96,
        "negative control should emit 96 function rows (32 trait methods + 32 impl methods + 32 free fns)"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second, strictly larger file reuses pooled column buffers with zero
/// retained heap growth and zero extra column allocations across all 21 non-tree catalog
/// relations plus `mention`, and verifies a non-reusing sink fails the zero-allocation invariant.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(linked);
    let decls = walk.named_declarations();
    let mention_decl = decls
        .first()
        .ok_or_else(|| "rust must declare mention".to_owned())?;
    let named = [mention_decl];

    let warmup_source = rich_module(48);
    let first_source = rich_module(16);
    let second_source = rich_module(32);
    let syntax_err_warmup = "fn a( { fn b( { fn c( { fn d( {";
    let syntax_err_first = "fn a( {";
    let syntax_err_second = "fn a( { fn b( {";

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for &rel in &answered {
        let (warm, first, second) = if rel == Relation::SyntaxError {
            (syntax_err_warmup, syntax_err_first, syntax_err_second)
        } else {
            (
                warmup_source.as_str(),
                first_source.as_str(),
                second_source.as_str(),
            )
        };
        let (warm_rows, _, _) =
            fill_one_relation(&mut reader, &mut symbols, &mut sink, rel, warm, false)?;
        let (first_rows, _, _) =
            fill_one_relation(&mut reader, &mut symbols, &mut sink, rel, first, false)?;
        let (second_rows, fill_blocks, fill_retained) =
            fill_one_relation(&mut reader, &mut symbols, &mut sink, rel, second, true)?;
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

    check_mention_reuse(
        &mut reader,
        &mut symbols,
        &mut sink,
        &named,
        (&warmup_source, &first_source, &second_source),
    )?;
    check_non_reusing_negative_control(&mut reader, &mut symbols, &second_source)?;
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
            path: SourcePath::from("columns.rs"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };

    super::tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        FunctionCheck::Crossings {
            demand,
            sink: &mut sink,
        },
    )
    .map_err(|err| format!("column crossing check failed: {err:?}"))?;

    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert_eq!(
        row_count, 120,
        "expected 120 function rows (40 trait methods + 40 impl methods + 40 free fns)"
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

/// Maximum permitted syntax-only peak heap multiplier over a ~256 KB Rust source file
/// (measured ~48.41x after Wave C2b-1b direct event streaming, parser drop-before-expand,
/// and lazy `Elements` hydration; pinned at 60x with ~24% headroom, down from 192x).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 60;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~256 KB Rust module.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = growth::generated_module(480);
    let kit = QuietKit;
    let linked =
        contract::provider(kit).map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(kit, &linked, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.rs"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    }
    .map_err(|err| format!("rust parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "rust parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = growth::generated_module(480);
    let tiny_source = b"pub fn add(a: i32, b: i32) -> i32 { a + b }\n";
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    let mut heap_reads = 0_usize;
    let result =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_naming_routing(
            SourcePath::from("routing.rs"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        );
    assert_eq!(heap_reads, 0, "this routing check must not sample the heap");
    result.map_err(|err| format!("rust naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.rs"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    }
    .map_err(|err| format!("rust scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "rust scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
    );
    // Explicitly request shapes. The shared syntax-only visit never builds them.
    // Repeated expressions stress the per-node vector with few distinct keys.
    let shapes = format!("fn f() {{ {} }}\n", "x();".repeat(32)).repeat(512);
    let _profiler = Profiler::builder().testing().build();
    let mut reader = linked.as_ref().walk.open();
    let mut retained = |source: &str| -> Result<(usize, usize), String> {
        let (rows, _, _) = fill_one_relation(
            &mut reader,
            &mut Symbols::default(),
            &mut ColumnSink::default(),
            Relation::ExpressionShape,
            source,
            false,
        )?;
        reader.release_tree();
        Ok((rows, HeapStats::get().curr_bytes))
    };
    let (tiny_rows, warm) = retained("fn f() { x(); }")?;
    let (large_rows, large) = retained(&shapes)?;
    let (again, tiny) = retained("fn f() { x(); }")?;
    assert!(
        large_rows > 65_536 && tiny_rows > 0,
        "shape rows must exceed the scratch budget before shrinking"
    );
    assert_eq!(again, tiny_rows, "tiny file shape count after reuse");
    let growth = large.max(tiny).saturating_sub(warm);
    assert!(
        growth <= SCRATCH_SHRINK_MAX_RETAINED_BYTES,
        "shape scratch retained {growth} bytes"
    );
    Ok(())
}

/// Runs all DHAT paired parser comparison, column reuse, crossing, leak-freedom, and linear
/// allocation scaling checks.
pub(super) fn check_allocations(manifest_dir: &str) -> Result<(), String> {
    let profiler = Profiler::builder().testing().build();
    let fixtures_dir = Path::new(manifest_dir).join("tests/fixtures/allocation");
    let samples = allocation_samples(&fixtures_dir)?;
    // Run all single-threaded DHAT checks before `paired_allocation_comparison`: calling
    // `ra_ap_syntax::SourceFile::parse` lazily spawns a global `ParseNodeDropper` background
    // thread on drop whose 100ms wakeups otherwise race with exact zero-allocation checks.
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    // End-of-process leak check: after one-time parser caches are initialized above, creating,
    // exercising, and dropping a full provider + reader + buffers must retain zero live blocks.
    let before_lifecycle = HeapStats::get();
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
        let walk = linked.as_ref().walk.as_ref();
        let answered = non_tree_answered(&linked);
        let small_source = growth::generated_module(32);
        let large_source = growth::generated_module(128);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.rs", large_source.as_bytes()),
            ("warmup_small.rs", small_source.as_bytes()),
            ("warmup_large2.rs", large_source.as_bytes()),
            ("warmup_small2.rs", small_source.as_bytes()),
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
            "small.rs",
            small_source.as_bytes(),
        )?;
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.rs",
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
    drop(profiler);

    // Run parse-memory and high-water shrink contracts before `paired_allocation_comparison`
    // spawns `ra_ap_syntax`'s background `ParseNodeDropper` thread.
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;

    {
        let _paired_profiler = Profiler::builder().testing().build();
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
    }
    Ok(())
}

/// Inspect this request before its tree and symbols are released.
struct Batch<'a> {
    /// Catalog relations selected by this provider.
    answered: &'a [Relation],
    /// Reusable column buffers for this fill.
    sink: &'a mut ColumnSink,
    /// Total rows observed across selected relations.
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

/// Reuse a pool between walks, checking either catalog or named relations.
enum Reuse<'a> {
    /// A catalog relation with an explicit column demand.
    Catalog {
        /// Reusable column buffers for this fill.
        sink: &'a mut ColumnSink,
        /// Whether this fill contributes to the measured sample.
        measure: bool,
        /// Row count after this fill.
        rows: &'a mut usize,
        /// Total heap blocks allocated by this fill.
        fill_blocks: &'a mut u64,
        /// Live heap bytes added by this fill.
        fill_retained: &'a mut usize,
        /// Catalog relation requested.
        rel: Relation,
        /// Columns requested from the provider.
        demand: Demand,
    },
    /// The named mention relation and its reuse checks.
    Mentions {
        /// Reusable column buffers for this fill.
        sink: &'a mut ColumnSink,
        /// Whether this fill contributes to the measured sample.
        measure: bool,
        /// Row count after this fill.
        rows: &'a mut usize,
        /// Total heap blocks allocated by this fill.
        fill_blocks: &'a mut u64,
        /// Live heap bytes added by this fill.
        fill_retained: &'a mut usize,
        /// Caller-selected named relations.
        named: &'a [&'a FileRelation],
        /// Whether every named column kept its pooled storage.
        columns_reused: &'a mut bool,
    },
}
impl CheckFile for Reuse<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        match self {
            Self::Catalog {
                sink,
                measure,
                rows,
                fill_blocks,
                fill_retained,
                rel,
                demand,
            } => {
                sink.recycle();
                let before = HeapStats::get();
                let answer = super::tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
                let after = HeapStats::get();
                assert!(
                    !matches!(answer, FactAnswer::Refused(_)),
                    "column reuse fill refused {rel:?}: {answer:?}"
                );
                if measure {
                    *fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                    *fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
                }
                *rows = sink.columns.first().map_or(0, Vec::len);
            }
            Self::Mentions {
                sink,
                measure,
                rows,
                fill_blocks,
                fill_retained,
                named,
                columns_reused,
            } => {
                sink.recycle();
                let pooled_ptrs: Vec<(*const CellWord, usize)> = sink
                    .pool
                    .iter()
                    .rev()
                    .take(5)
                    .map(|buf| (buf.as_ptr(), buf.capacity()))
                    .collect();
                let req = NamedRequest {
                    relations: named,
                    words: file.named_words,
                };
                let before = HeapStats::get();
                let answers = super::tables_fake::named(facts, req, &mut [sink]);
                let complete = matches!(answers.as_slice(), [Ok(FileRows::Complete)]);
                drop(answers);
                let after = HeapStats::get();
                assert!(
                    complete,
                    "mention fill must return a single Ok(FileRows::Complete)"
                );
                let emitted_ptrs: Vec<(*const CellWord, usize)> = sink
                    .columns
                    .iter()
                    .map(|buf| (buf.as_ptr(), buf.capacity()))
                    .collect();
                *columns_reused = pooled_ptrs.len() == 5 && emitted_ptrs == pooled_ptrs;
                if measure {
                    *fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                    *fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
                }
                *rows = sink.columns.first().map_or(0, Vec::len);
            }
        }
    }
}
/// Inspect allocation and dispatch behavior for the same function workload.
enum FunctionCheck<'a> {
    /// Fill into newly allocated columns for comparison.
    Negative {
        /// Columns requested from the provider.
        demand: Demand,
        /// Rows produced without column reuse.
        control_rows: &'a mut usize,
        /// Heap blocks consumed by the control.
        control_blocks: &'a mut u64,
    },
    /// Count transfers across the table boundary.
    Crossings {
        /// Columns requested from the provider.
        demand: Demand,
        /// Reusable column buffers for this fill.
        sink: &'a mut ColumnSink,
    },
}
impl CheckFile for FunctionCheck<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        match self {
            Self::Negative {
                demand,
                control_rows,
                control_blocks,
            } => {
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
                    matches!(answer, FactAnswer::Answered(_)),
                    "negative control fill must answer: {answer:?}"
                );
                *control_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                *control_rows = non_reusing.columns.first().map_or(0, Vec::len);
            }
            Self::Crossings { demand, sink } => {
                sink.recycle();
                let answer = super::tables_fake::fill(
                    facts,
                    Relation::Function,
                    &demand,
                    file.fact_words,
                    sink,
                );
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "column crossing fill must answer: {answer:?}"
                );
            }
        }
    }
}
