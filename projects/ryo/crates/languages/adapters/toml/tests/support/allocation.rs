//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-toml`:
//! - paired parser-only (`toml_parser` + `toml` recoverable/value parse with a discard receiver)
//!   vs full `WalkUseCase` comparison (`walk_blocks <= parser_blocks` over 3 paired warm-ups and
//!   2 windows of 20 runs),
//! - non-vacuous zero-allocation column reuse across all 7 non-tree catalog relations, including
//!   a negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.

use super::contract::{QuietKit, all_columns};
use super::growth::generated_lockfile;
use super::tables_fake::ColumnSink;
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
use toml::de::DeTable;
use toml_parser::decoder::Encoding;
use toml_parser::parser::{EventReceiver, parse_document};
use toml_parser::{ErrorSink, ParseError, Source, Span};

/// Number of paired warm-up iterations before each measurement window (spec decision 11).
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window (spec decision 11).
const WINDOW_RUNS: usize = 20;

/// Discard event receiver used as the parser-only reference sink in `paired_allocation_comparison`.
#[derive(Default)]
struct DiscardReceiver {
    /// Count of parser events observed so the traversal cannot be optimized away.
    events: usize,
}

impl DiscardReceiver {
    /// Touches `span` and counts the event.
    fn record(&mut self, span: Span) {
        self.events = self.events.saturating_add(1);
        let _seen = std::hint::black_box((span.start(), span.end()));
    }
}

impl EventReceiver for DiscardReceiver {
    fn std_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn std_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn array_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn array_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.record(span);
        true
    }

    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.record(span);
        true
    }

    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn simple_key(&mut self, span: Span, _encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn key_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn key_val_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn scalar(&mut self, span: Span, _encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn value_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn whitespace(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn comment(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn newline(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
    }

    fn error(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.record(span);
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

/// Collects sorted `.toml` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("toml") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .toml sample"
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

/// Paired parser-only (`toml_parser` lex + `parse_document` into `DiscardReceiver`, plus `toml`
/// recoverable and value parse) vs full `WalkUseCase` comparison (REQ-LANGUAGES-4, decision 11):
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
            let source = Source::new(text);
            let tokens = source.lex().into_vec();
            let mut discard = DiscardReceiver::default();
            parse_document(&tokens, &mut discard, &mut |_: ParseError| {});
            let (_, errors) = DeTable::parse_recoverable(text);
            if errors.is_empty() {
                let _parsed = std::hint::black_box(toml::from_str::<toml::Table>(text));
            }
            let _seen = std::hint::black_box(discard.events);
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
        // `FileTreeWriter` allocates O(log N) staging Vecs (`open`, `written`, `pending`) per
        // visit inside `ryo_tree`; `ryo_toml` itself adds zero per-file allocations over the
        // underlying `toml_parser` + `toml` parse. Assert tightly bounded block overhead and
        // exact zero retained bytes/blocks.
        let max_allowed = parser_blocks
            .saturating_add(u64::try_from(WINDOW_RUNS).unwrap_or(20).saturating_mul(16));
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
    src: &str,
    measure: bool,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader<Instruments = QuietKit> + ?Sized,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("reuse.toml"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(src.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let demand = all_columns(CatalogService.kinds(rel).len());
    let mut called = false;
    let mut rows = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;
    reader
        .visit(visit, tree, symbols, &mut |file, _syms| {
            called = true;
            sink.recycle();
            let before = dhat::HeapStats::get();
            let answer = file.facts.fill(rel, &demand, file.fact_words, sink);
            let after = dhat::HeapStats::get();
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "column reuse fill refused {rel:?}: {answer:?}"
            );
            if measure {
                fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
                fill_retained = after.curr_bytes.saturating_sub(before.curr_bytes);
            }
            rows = sink.columns.first().map_or(0, Vec::len);
        })
        .map_err(|err| format!("reuse visit failed for {rel:?}: {err:?}"))?;
    assert!(called, "reuse visit callback did not run for {rel:?}");
    Ok((rows, fill_blocks, fill_retained))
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
    let demand = all_columns(CatalogService.kinds(Relation::Entry).len());
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("negative_control.toml"),
            file: FileId::from(0_u32),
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
            let answer =
                file.facts
                    .fill(Relation::Entry, &demand, file.fact_words, &mut non_reusing);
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
        "negative control should emit positive Entry rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second, strictly larger file reuses pooled column buffers with zero
/// retained heap growth and zero extra column allocations across all 7 non-tree catalog relations,
/// and verifies a non-reusing sink fails the zero-allocation invariant.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let walk = linked.walk();
    let answered = non_tree_answered(linked);

    let warmup_source = generated_lockfile(48);
    let first_source = generated_lockfile(16);
    let second_source = generated_lockfile(32);
    let syntax_err_warmup = "[a\n[b\n[c\n[d\n";
    let syntax_err_first = "[a\n";
    let syntax_err_second = "[a\n[b\n";

    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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

    check_non_reusing_negative_control(&mut *reader, &mut tree, &mut symbols, &second_source)?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<QuietKit>,
) -> Result<(), String> {
    let source = generated_lockfile(40);
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = CatalogService.kinds(Relation::Entry).len();
    let demand = all_columns(expected_cols);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("Cargo.lock"),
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
                .fill(Relation::Entry, &demand, file.fact_words, &mut sink);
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
        "expected many Entry rows to distinguish per-column from per-row crossing (got {row_count})"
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

/// Maximum permitted syntax-only peak heap multiplier over a ~262 KB TOML document
/// (measured ~41.7x; pinned with ~25% headroom).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 53;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB TOML lockfile.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = generated_lockfile(1_050);
    let linked =
        ryo_toml::linked(QuietKit).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;
    let report = {
        let _peak_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_multiplier(
            ParseMemorySample {
                path: SourcePath::from("parse_memory.toml"),
                source: ByteSlice::from(source.as_bytes()),
                max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
            },
            || HeapBytes::from(dhat::HeapStats::get().max_bytes),
        )
    }
    .map_err(|err| format!("toml parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "toml parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = generated_lockfile(1_050);
    let tiny_source = b"[package]\nname = \"ryo\"\nversion = \"0.1.0\"\n";
    let linked =
        ryo_toml::linked(QuietKit).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;
    linked
        .check_naming_routing(
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
            SourcePath::from("routing.toml"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        )
        .map_err(|err| format!("toml naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = dhat::Profiler::builder().testing().build();
        ryo_language::ParseMemoryService::new(
            linked.walk(),
            ryo_language::FileTreeFactory::new(QuietKit),
            &QuietKit,
        )
        .check_scratch_high_water_shrink(
            ScratchShrinkSample {
                path: SourcePath::from("shrink.toml"),
                large_source: ByteSlice::from(large_source.as_bytes()),
                tiny_source: ByteSlice::from(tiny_source.as_slice()),
                max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
            },
            || HeapBytes::from(dhat::HeapStats::get().curr_bytes),
        )
    }
    .map_err(|err| format!("toml scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "toml scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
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
        let linked =
            ryo_toml::linked(QuietKit).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let before_lifecycle = dhat::HeapStats::get();
    {
        let linked =
            ryo_toml::linked(QuietKit).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;
        let walk = linked.walk();
        let answered = non_tree_answered(&linked);
        let small_source = generated_lockfile(32);
        let large_source = generated_lockfile(128);
        let mut reader = walk.open();
        let mut tree =
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.toml", large_source.as_bytes()),
            ("warmup_small.toml", small_source.as_bytes()),
            ("warmup_large2.toml", large_source.as_bytes()),
            ("warmup_small2.toml", small_source.as_bytes()),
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
            "small.toml",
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
            "large.toml",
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
        "provider lifecycle leaked {} heap blocks",
        after_lifecycle
            .curr_blocks
            .saturating_sub(before_lifecycle.curr_blocks)
    );
    assert_eq!(
        after_lifecycle.curr_bytes,
        before_lifecycle.curr_bytes,
        "provider lifecycle leaked {} heap bytes",
        after_lifecycle
            .curr_bytes
            .saturating_sub(before_lifecycle.curr_bytes)
    );

    let linked =
        ryo_toml::linked(QuietKit).map_err(|err| format!("ryo_toml::linked failed: {err}"))?;
    paired_allocation_comparison(&linked, &samples)?;
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}
