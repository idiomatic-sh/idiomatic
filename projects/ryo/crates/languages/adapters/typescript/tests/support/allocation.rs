//! DHAT heap allocation, paired parser-only comparison, leak-freedom, linear scaling,
//! column-crossing, and non-vacuous zero-allocation reuse proofs for `idiomatic-sh-ryo-typescript`.

use super::contract::{QuietKit, all_columns};
use super::growth::generated_module;
use super::tables_fake::ColumnSink;
use oxc_allocator::Allocator;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;
use ryo_language::Connected as _;
use ryo_language::LanguageChecks as _;
use ryo_language::ParseMemory as _;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, Coverage, FactAnswer, FieldRequest, FileId,
    FileTree, HeapBytes, LanguageConnection, LanguageNaming, NoteRequest, NumberedReader,
    ParseMemoryMultiplier, ParseMemorySample, Relation, ScratchShrinkSample, SourcePath, Symbols,
    TableFill, VisitRequest, WalkRequest, WordRequest,
};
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
    fn enter_node(&mut self, kind: oxc_ast::AstKind<'a>) {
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
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

/// Collects all non-tree catalog relations answered by `linked`.
fn non_tree_answered(linked: &LanguageConnection<QuietKit>) -> Vec<Relation> {
    let walk = linked.walk();
    CatalogService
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
    tree: &mut FileTree<QuietKit>,
    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    path: &str,
    source: &[u8],
) -> Result<usize, String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    let mut rows_written = 0_usize;
    reader
        .visit(visit, tree, symbols, &mut |file, _syms| {
            called = true;
            for &rel in answered {
                sink.recycle();
                let demand = all_columns(CatalogService.kinds(rel).len());
                let answer = file.facts.fill(rel, &demand, file.fact_words, sink);
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "walk_and_fill for {rel:?} must answer: {answer:?}"
                );
                let rows = sink.columns.first().map_or(0, Vec::len);
                rows_written = rows_written.saturating_add(rows);
            }
        })
        .map_err(|err| format!("walk_and_fill failed on {path}: {err:?}"))?;
    assert!(called, "walk_and_fill callback did not run for {path}");
    Ok(rows_written)
}

/// Reusable per-file walk buffers for single-relation column reuse probes.
struct ReuseBuffers {
    /// Reusable file tree arena.
    tree: FileTree<QuietKit>,
    /// Reusable symbol table arena.
    symbols: Symbols,
    /// Reusable column buffer pool.
    sink: ColumnSink,
}
impl ReuseBuffers {
    /// Open the worker buffers once outside the measurement loop.
    fn new(trees: &impl ryo_language::FileTrees<Instruments = QuietKit>) -> Self {
        Self {
            tree: trees.empty(),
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

/// Returns whether `rel` triggers a lazy `oxc_semantic`, CFG, or regex-pattern pass on first fill.
const fn uses_lazy_pass(rel: Relation) -> bool {
    matches!(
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
    )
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

/// Walks one distinct file and fills `rel`, measuring both cold first fill and (for lazy-pass
/// relations) warm second fill on the same file, plus column buffer pointer+capacity reuse.
fn fill_one_relation<R>(
    reader: &mut R,
    bufs: &mut ReuseBuffers,
    rel: Relation,
    probe: ProbeFile<'_>,
) -> Result<(usize, u64, usize, bool), String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let width = CatalogService.kinds(rel).len();
    let demand = all_columns(width);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(probe.path),
            file: probe.file_id,
            source: ByteSlice::from(probe.src.as_bytes()),
            fields: FieldRequest::Wanted,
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
    reader
        .visit(
            visit,
            &mut bufs.tree,
            &mut bufs.symbols,
            &mut |file, _syms| {
                called = true;
                bufs.sink.recycle();
                let pooled = pooled_column_ptrs(&bufs.sink, width);
                let before = dhat::HeapStats::get();
                let answer = file
                    .facts
                    .fill(rel, &demand, file.fact_words, &mut bufs.sink);
                let after = dhat::HeapStats::get();
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "column reuse fill did not answer {rel:?}: {answer:?}"
                );
                let cold_reused = columns_matched_pool(&bufs.sink, &pooled, width);
                rows = bufs.sink.columns.first().map_or(0, Vec::len);
                if probe.measure && uses_lazy_pass(rel) {
                    // Lazy-pass relations run oxc_semantic/CFG/regex on cold first fill; assert
                    // column buffers were still reused and that a warm second fill on the same
                    // file allocates 0 blocks and retains 0 bytes.
                    bufs.sink.recycle();
                    let warm_pooled = pooled_column_ptrs(&bufs.sink, width);
                    let before_warm = dhat::HeapStats::get();
                    let warm_answer =
                        file.facts
                            .fill(rel, &demand, file.fact_words, &mut bufs.sink);
                    let after_warm = dhat::HeapStats::get();
                    assert!(
                        matches!(warm_answer, FactAnswer::Answered(_)),
                        "warm reuse fill did not answer {rel:?}: {warm_answer:?}"
                    );
                    columns_reused =
                        cold_reused && columns_matched_pool(&bufs.sink, &warm_pooled, width);
                    fill_blocks = after_warm
                        .total_blocks
                        .saturating_sub(before_warm.total_blocks);
                    fill_retained = after_warm.curr_bytes.saturating_sub(before_warm.curr_bytes);
                } else {
                    columns_reused = cold_reused;
                    if probe.measure {
                        fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                        fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
                    }
                }
            },
        )
        .map_err(|err| format!("reuse visit failed for {rel:?} ({}): {err:?}", probe.path))?;
    assert!(called, "reuse visit callback did not run for {rel:?}");
    Ok((rows, fill_blocks, fill_retained, columns_reused))
}

/// Negative control: a sink whose `take()` returns `Vec::new()` must allocate blocks on fill.
fn check_non_reusing_negative_control<R>(
    reader: &mut R,
    tree: &mut FileTree<QuietKit>,
    symbols: &mut Symbols,
    source: &str,
) -> Result<(), String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let demand = all_columns(CatalogService.kinds(Relation::Function).len());
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("control.ts"),
            file: FileId::from(7_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut control_called = false;
    let mut control_blocks = 0_u64;
    let mut control_rows = 0_usize;
    reader
        .visit(visit, tree, symbols, &mut |file, _syms| {
            control_called = true;
            let mut non_reusing = NonReusingSink::default();
            let before = dhat::HeapStats::get();
            let answer = file.facts.fill(
                Relation::Function,
                &demand,
                file.fact_words,
                &mut non_reusing,
            );
            let after = dhat::HeapStats::get();
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "negative control fill must answer: {answer:?}"
            );
            control_blocks = after.total_blocks.saturating_sub(before.total_blocks);
            control_rows = non_reusing.columns.first().map_or(0, Vec::len);
        })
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
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let walk = linked.walk();
    let answered = non_tree_answered(linked);
    assert_eq!(
        answered.len(),
        31,
        "TypeScript walk must answer 31 non-tree catalog relations"
    );

    let warmup_source = generated_module(48);
    let first_source = generated_module(16);
    let second_source = generated_module(32);
    let syntax_err_warmup = "function a( { function b( { function c( { function d( {";
    let syntax_err_first = "function a( {";
    let syntax_err_second = "function a( { function b( {";

    let mut reader = walk.open();
    let mut bufs = ReuseBuffers::new(&ryo_language::FileTreeFactory::new(QuietKit));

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
        let (warm_rows, _, _, _) = fill_one_relation(
            &mut *reader,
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
            &mut *reader,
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
            &mut *reader,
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

    check_non_reusing_negative_control(
        &mut *reader,
        &mut bufs.tree,
        &mut bufs.symbols,
        &second_source,
    )?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let source = generated_module(40);
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = CatalogService.kinds(Relation::Function).len();
    let demand = all_columns(expected_cols);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("columns.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            called = true;
            sink.recycle();
            let answer = file
                .facts
                .fill(Relation::Function, &demand, file.fact_words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "column crossing fill must answer: {answer:?}"
            );
        })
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

/// Compares Oxc parser + semantic + AST traversal allocations against `ryo_typescript` walk
/// over paired warm-ups and measurement windows on `tests/fixtures/allocation/*.ts`.
fn paired_allocation_comparison(
    linked: &LanguageConnection<QuietKit>,
    samples: &[(String, Vec<u8>)],
) -> Result<(), String> {
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };

        let mut run_walk = || -> Result<(), String> {
            let mut visited = false;
            reader
                .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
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

        let before_walk = dhat::HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_walk()?;
        }
        let after_walk = dhat::HeapStats::get();

        let before_parser = dhat::HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_parser();
        }
        let after_parser = dhat::HeapStats::get();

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
        // Walk parses with Oxc into reused `OxcWalkScratch` and `FileTree` buffers; per-run
        // overhead beyond the single-slab Oxc parser is solely `FileTreeWriter`'s staging vectors
        // (~12 blocks/run on `types.ts`) with zero retained bytes/blocks and zero adapter heap
        // allocations after warmup.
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
    before_small: &dhat::HeapStats,
    after_small: &dhat::HeapStats,
    before_large: &dhat::HeapStats,
    after_large: &dhat::HeapStats,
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
    let source = generated_module(580);
    let linked = ryo_typescript::linked(QuietKit)
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
    let report = {
        let _peak_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_multiplier(
            ParseMemorySample {
                path: SourcePath::from("parse_memory.ts"),
                source: ByteSlice::from(source.as_bytes()),
                max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
            },
            || HeapBytes::from(dhat::HeapStats::get().max_bytes),
        )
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
    let large_source = generated_module(580);
    let tiny_source = b"export function add(a: number, b: number): number { return a + b; }\n";
    let linked = ryo_typescript::linked(QuietKit)
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
    linked
        .check_naming_routing(
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
            SourcePath::from("routing.ts"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        )
        .map_err(|err| format!("typescript naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_scratch_high_water_shrink(
            ScratchShrinkSample {
                path: SourcePath::from("shrink.ts"),
                large_source: ByteSlice::from(large_source.as_bytes()),
                tiny_source: ByteSlice::from(tiny_source.as_slice()),
                max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
            },
            || HeapBytes::from(dhat::HeapStats::get().curr_bytes),
        )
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
    let profiler = dhat::Profiler::builder().testing().build();
    let fixtures_dir = Path::new(manifest_dir).join("tests/fixtures/allocation");
    let samples = allocation_samples(&fixtures_dir)?;

    {
        let linked = ryo_typescript::linked(QuietKit)
            .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let before_lifecycle = dhat::HeapStats::get();
    {
        let linked = ryo_typescript::linked(QuietKit)
            .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
        let walk = linked.walk();
        let answered = non_tree_answered(&linked);
        let small_source = generated_module(32);
        let large_source = generated_module(128);
        let mut reader = walk.open();
        let mut tree =
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.ts", large_source.as_bytes()),
            ("warmup_small.ts", small_source.as_bytes()),
            ("warmup_large2.ts", large_source.as_bytes()),
            ("warmup_small2.ts", small_source.as_bytes()),
        ] {
            let _: usize = walk_and_fill(
                &mut *reader,
                &answered,
                &mut tree,
                &mut symbols,
                &mut sink,
                name,
                bytes,
            )?;
        }

        let before_small = dhat::HeapStats::get();
        let small_rows = walk_and_fill(
            &mut *reader,
            &answered,
            &mut tree,
            &mut symbols,
            &mut sink,
            "small.ts",
            small_source.as_bytes(),
        )?;
        let after_small = dhat::HeapStats::get();

        let before_large = dhat::HeapStats::get();
        let large_rows = walk_and_fill(
            &mut *reader,
            &answered,
            &mut tree,
            &mut symbols,
            &mut sink,
            "large.ts",
            large_source.as_bytes(),
        )?;
        let after_large = dhat::HeapStats::get();

        assert!(
            small_rows > 0 && large_rows > small_rows,
            "walk_and_fill must produce positive rows scaling with input size"
        );
        assert_leak_free_and_linear(&before_small, &after_small, &before_large, &after_large);
    }
    let after_lifecycle = dhat::HeapStats::get();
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
        let linked = ryo_typescript::linked(QuietKit)
            .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
    }
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}
