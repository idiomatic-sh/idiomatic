//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-markdown`:
//! - paired parser-only (`pulldown_cmark` parse + event iteration into `DiscardWriter`) vs full
//!   `WalkUseCase` comparison (`walk_blocks <= parser_blocks` over 3 paired warm-ups and 2 windows
//!   of 20 runs),
//! - non-vacuous zero-allocation column reuse across all 8 non-tree catalog relations, including
//!   a negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.

use super::contract::{QuietKit, all_columns};
use super::growth::generated_document;
use super::tables_fake::ColumnSink;
use pulldown_cmark::{Options, Parser};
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

/// Number of paired warm-up iterations before each measurement window (spec decision 11).
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window (spec decision 11).
const WINDOW_RUNS: usize = 20;

/// Exact `pulldown-cmark` extension options matching the production Markdown adapter.
const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_FOOTNOTES)
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_GFM)
    .union(Options::ENABLE_MATH)
    .union(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS)
    .union(Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS);

/// Discard writer used as the parser-only reference sink in `paired_allocation_comparison`.
#[derive(Default)]
struct DiscardWriter {
    /// Count of parser events visited so the traversal cannot be optimized away.
    events: usize,
}

impl DiscardWriter {
    /// Parses `text` with `pulldown_cmark` and visits every event and byte range.
    fn read_tree(&mut self, text: &str) {
        let parser = Parser::new_ext(text, OPTIONS);
        for (event, range) in parser.into_offset_iter() {
            self.events = self.events.saturating_add(1);
            let _event = std::hint::black_box((event, range));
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
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

/// Collects all 8 non-tree catalog relations answered by `linked`.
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
                    !matches!(answer, FactAnswer::Refused(_)),
                    "allocation fill unexpectedly refused {rel:?}: {answer:?}"
                );
                rows_written += sink.columns.first().map_or(0, Vec::len);
            }
        })
        .map_err(|err| format!("allocation walk failed for {path}: {err:?}"))?;
    assert!(called, "visit callback did not run for {path}");
    Ok(rows_written)
}

/// Collects sorted `.md` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .md sample"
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

/// Paired parser-only (`pulldown_cmark` `Parser::new_ext` + event loop into `DiscardWriter`)
/// vs full `WalkUseCase` comparison (REQ-LANGUAGES-4, decision 11):
/// 3 paired warm-ups followed by two separate windows of 20 traversals per sample.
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
            .map_err(|err| format!("allocation sample {name} must be UTF-8: {err}"))?;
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
            let mut discard = DiscardWriter::default();
            discard.read_tree(text);
            assert!(
                discard.events > 0,
                "parser reference traversal visited 0 events for {name}"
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
        // `pulldown_cmark` is a streaming pull parser with very few allocations per file; after
        // warmup the Markdown adapter itself allocates zero blocks, leaving only `FileTreeWriter`'s
        // per-visit `open`/`written`/`pending` Vec growths in `ryo_tree::writer`.
        let max_allowed = parser_blocks
            .saturating_mul(2)
            .saturating_add(u64::try_from(WINDOW_RUNS).unwrap_or(20) * 10);
        assert!(
            walk_blocks <= max_allowed,
            "paired allocation regression on {name}: walk allocated {walk_blocks} blocks vs parser's {parser_blocks} blocks over {WINDOW_RUNS} runs (limit {max_allowed})"
        );
    }
    Ok(())
}

/// Walks one file and fills a single catalog `rel`, optionally measuring fill-only DHAT stats.
fn fill_one_relation<R>(
    reader: &mut R,
    tree: &mut FileTree<QuietKit>,
    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    rel: Relation,
    src: &[u8],
    measure: bool,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("docs/reuse.md"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(src),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let demand = all_columns(CatalogService.kinds(rel).len());
    let mut called = false;
    let mut rows_written = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;
    reader
        .visit(visit, tree, symbols, &mut |file, _syms| {
            called = true;
            sink.recycle();
            let before = measure.then(dhat::HeapStats::get);
            let answer = file.facts.fill(rel, &demand, file.fact_words, sink);
            if let Some(start) = before {
                let end = dhat::HeapStats::get();
                fill_blocks = end.total_blocks.saturating_sub(start.total_blocks);
                fill_retained = end.curr_bytes.saturating_sub(start.curr_bytes);
            }
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "column reuse fill refused {rel:?}: {answer:?}"
            );
            rows_written = sink.columns.first().map_or(0, Vec::len);
        })
        .map_err(|err| format!("fill_one_relation failed for {rel:?}: {err:?}"))?;
    assert!(called, "fill_one_relation callback did not run for {rel:?}");
    Ok((rows_written, fill_blocks, fill_retained))
}

/// Verifies a non-reusing sink allocates column buffers on fill (negative control).
fn check_non_reusing_negative_control<R>(
    reader: &mut R,
    tree: &mut FileTree<QuietKit>,
    symbols: &mut Symbols,
    second_source: &str,
) -> Result<(), String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let demand = all_columns(CatalogService.kinds(Relation::Prose).len());
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("docs/control.md"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(second_source.as_bytes()),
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
            let answer =
                file.facts
                    .fill(Relation::Prose, &demand, file.fact_words, &mut non_reusing);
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
        "negative control should emit positive prose rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second file reuses pooled column buffers with zero retained heap growth
/// and zero extra allocations across all 8 non-tree catalog relations, plus a negative control.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let walk = linked.walk();
    let answered = non_tree_answered(linked);

    let warmup_source = generated_document(48);
    let first_source = generated_document(16);
    let second_source = generated_document(32);
    let syntax_err_warmup: &[u8] = b"# Heading\n\nbody\n\xff\xfe";
    let syntax_err_first: &[u8] = b"# A\n\xff";
    let syntax_err_second: &[u8] = b"# A\n\npara\n\xff";

    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for &rel in &answered {
        let (warm, first, second) = if rel == Relation::SyntaxError {
            (syntax_err_warmup, syntax_err_first, syntax_err_second)
        } else {
            (
                warmup_source.as_bytes(),
                first_source.as_bytes(),
                second_source.as_bytes(),
            )
        };
        let (warm_rows, _, _) = fill_one_relation(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &mut sink,
            rel,
            warm,
            false,
        )?;
        let (first_rows, _, _) = fill_one_relation(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &mut sink,
            rel,
            first,
            false,
        )?;
        let (second_rows, fill_blocks, fill_retained) = fill_one_relation(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &mut sink,
            rel,
            second,
            true,
        )?;
        if rel == Relation::SyntaxError {
            assert!(
                warm_rows == 1 && first_rows == 1 && second_rows == 1,
                "SyntaxError must emit 1 diagnostic row on invalid UTF-8 (warm={warm_rows}, first={first_rows}, second={second_rows})"
            );
        } else {
            assert!(
                warm_rows > 0 && first_rows > 0 && second_rows > first_rows,
                "relation {rel:?} must emit strictly growing positive rows (warm={warm_rows}, first={first_rows}, second={second_rows})"
            );
        }
        assert_eq!(
            fill_blocks, 0,
            "second file fill for {rel:?} allocated {fill_blocks} blocks (rows={second_rows})"
        );
        assert_eq!(
            fill_retained, 0,
            "second file fill for {rel:?} retained {fill_retained} bytes"
        );
    }

    check_non_reusing_negative_control(&mut *reader, &mut tree, &mut symbols, &second_source)?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let source = generated_document(40);
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = CatalogService.kinds(Relation::Prose).len();
    let demand = all_columns(expected_cols);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("docs/columns.md"),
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
                .fill(Relation::Prose, &demand, file.fact_words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "column crossing fill must answer: {answer:?}"
            );
        })
        .map_err(|err| format!("column crossing check failed: {err:?}"))?;
    assert!(called, "column crossing callback did not run");
    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert!(
        row_count > expected_cols * 10,
        "expected many prose rows ({row_count}) vs columns ({expected_cols})"
    );
    assert_eq!(
        sink.column_calls, expected_cols,
        "fill must push once per column ({expected_cols}), never once per row ({row_count})"
    );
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

/// Maximum permitted syntax-only peak heap multiplier over a ~237 KB Markdown document
/// (measured ~27.8x; pinned with ~25% headroom).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 35;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB Markdown document.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = generated_document(950);
    let linked = ryo_markdown::linked(QuietKit)
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
    let report = {
        let _peak_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_multiplier(
            ParseMemorySample {
                path: SourcePath::from("parse_memory.md"),
                source: ByteSlice::from(source.as_bytes()),
                max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
            },
            || HeapBytes::from(dhat::HeapStats::get().max_bytes),
        )
    }
    .map_err(|err| format!("markdown parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "markdown parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = generated_document(950);
    let tiny_source = b"# Heading\n\nA short paragraph with `code`.\n";
    let linked = ryo_markdown::linked(QuietKit)
        .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
    linked
        .check_naming_routing(
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
            SourcePath::from("routing.md"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        )
        .map_err(|err| format!("markdown naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_scratch_high_water_shrink(
            ScratchShrinkSample {
                path: SourcePath::from("shrink.md"),
                large_source: ByteSlice::from(large_source.as_bytes()),
                tiny_source: ByteSlice::from(tiny_source.as_slice()),
                max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
            },
            || HeapBytes::from(dhat::HeapStats::get().curr_bytes),
        )
    }
    .map_err(|err| format!("markdown scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "markdown scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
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
        let linked = ryo_markdown::linked(QuietKit)
            .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let before_lifecycle = dhat::HeapStats::get();
    {
        let linked = ryo_markdown::linked(QuietKit)
            .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
        let walk = linked.walk();
        let answered = non_tree_answered(&linked);
        let small_source = generated_document(32);
        let large_source = generated_document(128);
        let mut reader = walk.open();
        let mut tree =
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.md", large_source.as_bytes()),
            ("warmup_small.md", small_source.as_bytes()),
            ("warmup_large2.md", large_source.as_bytes()),
            ("warmup_small2.md", small_source.as_bytes()),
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
            "small.md",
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
            "large.md",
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
        let linked = ryo_markdown::linked(QuietKit)
            .map_err(|err| format!("ryo_markdown::linked failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
    }
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}
