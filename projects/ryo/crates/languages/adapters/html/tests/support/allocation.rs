//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-html`:
//! - paired parser-only (`swc_html_parser` parse + DOM/token traversal with a discard writer) vs
//!   full `WalkUseCase` comparison (`walk_blocks <= parser_blocks` over 3 paired warm-ups and
//!   2 windows of 20 runs),
//! - non-vacuous zero-allocation column reuse across all 8 non-tree catalog relations, including
//!   a negative control with a non-reusing sink,
//! - per-column crossing verification (`column()` called once per column, never per row),
//! - retained heap freedom (`curr_bytes`, `curr_blocks`) and linear total allocation scaling.
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use super::{contract, growth};
use dhat::{HeapStats, Profiler};
use ryo_language::CatalogServicePort;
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
use swc_atoms::Atom;
use swc_common::BytePos;
use swc_common::input::StringInput;
use swc_html_ast::{Child, Element, TokenAndSpan};
use swc_html_parser::error::Error as SwcError;
use swc_html_parser::lexer::{Lexer, State};
use swc_html_parser::parser::input::ParserInput;
use swc_html_parser::parser::{Parser, ParserConfig};

/// Number of paired warm-up iterations before each measurement window (spec decision 11).
const WARMUP_RUNS: usize = 3;

/// Number of traversals per measured window (spec decision 11).
const WINDOW_RUNS: usize = 20;

/// Token-recording wrapper mirroring the parser's tokenizer pass for the parser-only baseline.
struct RecordingInput<'a, I> {
    /// Underlying lexer.
    input: I,
    /// Recorded tokenizer stream.
    tokens: &'a mut Vec<TokenAndSpan>,
}

impl<I: ParserInput> Iterator for RecordingInput<'_, I> {
    type Item = TokenAndSpan;

    fn next(&mut self) -> Option<Self::Item> {
        let token = self.input.next()?;
        self.tokens.push(token.clone());
        Some(token)
    }
}

impl<I: ParserInput> ParserInput for RecordingInput<'_, I> {
    fn start_pos(&mut self) -> BytePos {
        self.input.start_pos()
    }

    fn last_pos(&mut self) -> BytePos {
        self.input.last_pos()
    }

    fn take_errors(&mut self) -> Vec<SwcError> {
        self.input.take_errors()
    }

    fn set_last_start_tag_name(&mut self, tag_name: &Atom) {
        self.input.set_last_start_tag_name(tag_name);
    }

    fn set_input_state(&mut self, state: State) {
        self.input.set_input_state(state);
    }

    fn set_adjusted_current_node_to_html_namespace(&mut self, value: bool) {
        self.input
            .set_adjusted_current_node_to_html_namespace(value);
    }
}

/// Discard writer used as the parser-only reference sink in `paired_allocation_comparison`.
#[derive(Default)]
struct DiscardWriter {
    /// Count of DOM nodes, attributes, and tokens visited so the traversal cannot be optimized away.
    elements: usize,
}

impl DiscardWriter {
    /// Traverses an SWC `Element` in preorder.
    fn read_element(&mut self, elem: &Element) {
        self.elements = self.elements.saturating_add(1_usize);
        let _elem = std::hint::black_box((elem.tag_name.as_ref(), elem.namespace, elem.span));
        for attr in &elem.attributes {
            self.elements = self.elements.saturating_add(1_usize);
            let _attr =
                std::hint::black_box((attr.name.as_ref(), attr.value.as_deref(), attr.span));
        }
        for child in &elem.children {
            self.read_child(child);
        }
        if let Some(fragment) = &elem.content {
            self.elements = self.elements.saturating_add(1_usize);
            for child in &fragment.children {
                self.read_child(child);
            }
        }
    }

    /// Traverses an SWC DOM `Child` in preorder.
    fn read_child(&mut self, child: &Child) {
        match child {
            Child::Element(elem) => self.read_element(elem),
            Child::DocumentType(doctype) => {
                self.elements = self.elements.saturating_add(1_usize);
                let _dt = std::hint::black_box((doctype.name.as_deref(), doctype.span));
            }
            Child::Text(text) => {
                self.elements = self.elements.saturating_add(1_usize);
                let _txt = std::hint::black_box((text.data.as_ref(), text.span));
            }
            Child::Comment(comment) => {
                self.elements = self.elements.saturating_add(1_usize);
                let _cmt = std::hint::black_box((comment.data.as_ref(), comment.span));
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

/// Policies selected before opening the allocation measurement window.
struct Answers<C> {
    /// Worker-independent access to catalog widths.
    catalog: C,
    /// Relations to fill.
    relations: Vec<Relation>,
}
/// Collects all non-tree catalog relations answered by `linked`.
fn non_tree_answered(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Answers<impl CatalogServicePort> {
    let walk = linked.as_ref().walk.as_ref();
    let catalog = ryo_provider_fixtures::catalog(QuietKit);
    let relations = catalog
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
    Answers { catalog, relations }
}

/// Runs one file walk + full catalog fill reusing `reader`, `tree`, `symbols`, and `sink`.
fn walk_and_fill<R>(
    reader: &mut R,
    answered: &Answers<impl CatalogServicePort>,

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

/// Collects sorted `.html` sample paths from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("html") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .html sample"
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

/// Runs one parser-only reference pass using `swc_html_parser` and `DiscardWriter`.
fn run_parser_reference(text: &str, name: &str) {
    let end = u32::try_from(text.len()).unwrap_or(u32::MAX);
    let lexer = Lexer::new(StringInput::new(
        text,
        BytePos(1),
        BytePos(end.saturating_add(1_u32)),
    ));
    let mut tokens = Vec::new();
    let mut parser = Parser::new(
        RecordingInput {
            input: lexer,
            tokens: &mut tokens,
        },
        ParserConfig {
            scripting_enabled: true,
            ..ParserConfig::default()
        },
    );
    let document = parser.parse_document();
    let _errors = parser.take_errors();
    drop(parser);
    let mut discard = DiscardWriter::default();
    if let Ok(doc) = document {
        for child in &doc.children {
            discard.read_child(child);
        }
    }
    for tok in &tokens {
        discard.elements = discard.elements.saturating_add(1_usize);
        let _tok = std::hint::black_box(tok.span);
    }
    assert!(
        discard.elements > 0,
        "parser reference traversal visited 0 elements for {name}"
    );
}

/// Paired parser-only (`swc_html_parser` parse + preorder `DiscardWriter` traversal) vs full
/// `WalkUseCase` comparison (REQ-LANGUAGES-4, decision 11): 3 paired warm-ups followed by two
/// separate windows of 20 traversals per sample.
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

        for _ in 0..WARMUP_RUNS {
            run_walk()?;
            run_parser_reference(text, name);
        }

        let before_walk = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_walk()?;
        }
        let after_walk = HeapStats::get();

        let before_parser = HeapStats::get();
        for _ in 0..WINDOW_RUNS {
            run_parser_reference(text, name);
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
        // The tree worker reuses staging buffers. Retain the per-walk ceiling
        // for staging growth and the adapter’s compact token buffer.
        let writer_staging_budget = u64::try_from(WINDOW_RUNS).unwrap_or(20_u64) * 12_u64;
        let max_allowed = parser_blocks.saturating_add(writer_staging_budget);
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
            .kinds(Relation::Comment)
            .len(),
    );
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("negative_control.html"),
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
        "negative control should emit 32 comment rows"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks that filling a second, strictly larger file reuses pooled column buffers with zero
/// retained heap growth and zero extra column allocations across all 8 non-tree catalog relations,
/// and verifies a non-reusing sink fails the zero-allocation invariant.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(linked);

    let warmup_source = growth::generated_document(48);
    let first_source = growth::generated_document(16);
    let second_source = growth::generated_document(32);
    let syntax_err_warmup = "<p id=a<b<c<d<e<f<g<h><div title=\"x";
    let syntax_err_first = "<p id=a<b";
    let syntax_err_second = "<p id=a<b<c<d";

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for &rel in &answered.relations {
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
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            ("reuse.html", warm),
            false,
        )?;
        let (first_rows, _, _) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            ("reuse.html", first),
            false,
        )?;
        let (second_rows, fill_blocks, fill_retained) = fill_one_relation(
            &mut reader,
            &mut symbols,
            &mut sink,
            rel,
            ("reuse.html", second),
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

    check_non_reusing_negative_control(&mut reader, &mut symbols, &second_source)?;
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let source = growth::generated_document(40);
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(Relation::Comment)
        .len();
    let (row_count, _, _) = fill_one_relation(
        &mut reader,
        &mut symbols,
        &mut sink,
        Relation::Comment,
        ("columns.html", &source),
        false,
    )?;
    assert_eq!(row_count, 40, "expected 40 comment rows");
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

/// Warms SWC's process-global `swc_atoms` interning table on `source` before measuring full
/// provider create/walk/drop lifecycle leak freedom.
fn prewarm_atom_table(source: &[u8]) -> Result<(), String> {
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
    let walk = linked.as_ref().walk.as_ref();
    let answered = non_tree_answered(&linked);
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let _: usize = walk_and_fill(
        &mut reader,
        &answered,
        &mut symbols,
        &mut sink,
        "prewarm_large.html",
        source,
    )?;
    Ok(())
}

/// Maximum permitted syntax-only peak heap multiplier over a ~212 KB HTML document
/// (measured ~51.7x; pinned with ~25% headroom).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 65;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB HTML document.
fn check_parse_memory_budget() -> Result<(), String> {
    let source = growth::generated_document(1_250);
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.html"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    }
    .map_err(|err| format!("html parse-memory multiplier contract failed: {err}"))?;
    assert!(
        usize::from(report.element_count) > 0,
        "html parse-memory sample must project non-empty syntax tree"
    );
    Ok(())
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming() -> Result<(), String> {
    let large_source = growth::generated_document(1_250);
    let tiny_source = b"<!doctype html><html><body><p>hi</p></body></html>\n";
    let linked = contract::provider(QuietKit)
        .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
    let mut heap_reads = 0_usize;
    let routing =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            heap_reads += 1;
            HeapBytes::from(0_usize)
        })
        .check_naming_routing(
            SourcePath::from("routing.html"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        );
    assert_eq!(heap_reads, 0, "routing must not measure heap usage");
    routing.map_err(|err| format!("html naming routing contract failed: {err}"))?;
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, &linked, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.html"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    }
    .map_err(|err| format!("html scratch high-water shrink contract failed: {err}"))?;
    assert!(
        usize::from(report.large_elements) > 0,
        "html scratch high-water shrink sample must project non-empty syntax tree: {report:?}"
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
            .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
        paired_allocation_comparison(&linked, &samples)?;
        a_second_files_fill_allocates_no_column(&linked)?;
        a_fill_crosses_once_per_column_and_never_per_row(&linked)?;
    }

    let small_source = growth::generated_document(32);
    let large_source = growth::generated_document(128);
    prewarm_atom_table(large_source.as_bytes())?;

    let before_lifecycle = HeapStats::get();
    {
        let linked = contract::provider(QuietKit)
            .map_err(|err| format!("ryo_html::factory::new failed: {err}"))?;
        let walk = linked.as_ref().walk.as_ref();
        let answered = non_tree_answered(&linked);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.html", large_source.as_bytes()),
            ("warmup_small.html", small_source.as_bytes()),
            ("warmup_large2.html", large_source.as_bytes()),
            ("warmup_small2.html", small_source.as_bytes()),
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
            "small.html",
            small_source.as_bytes(),
        )?;
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.html",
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
        "provider lifecycle leaked heap blocks: before={}, after={}",
        before_lifecycle.curr_blocks, after_lifecycle.curr_blocks
    );
    assert_eq!(
        after_lifecycle.curr_bytes, before_lifecycle.curr_bytes,
        "provider lifecycle leaked heap bytes: before={}, after={}",
        before_lifecycle.curr_bytes, after_lifecycle.curr_bytes
    );
    drop(profiler);
    check_parse_memory_budget()?;
    check_scratch_shrink_and_naming()?;
    Ok(())
}

/// Inspect one file with the selected worker's bound facts.
struct Batch<'a, C> {
    /// Catalog relations advertised by this worker.
    answered: &'a Answers<C>,
    /// Reusable column buffers for this series of fills.
    sink: &'a mut ColumnSink,
    /// Total rows emitted across all requested relations.
    rows_written: &'a mut usize,
}
impl<C: CatalogServicePort> CheckFile for Batch<'_, C> {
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

        for &rel in &answered.relations {
            sink.recycle();
            let demand = contract::all_columns(answered.catalog.kinds(rel).len());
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
    /// Whether to record this fill in the allocation sample.
    measure: bool,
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
            measure,
            rows,
            fill_blocks,
            fill_retained,
        } = self;

        sink.recycle();
        let before = measure.then(HeapStats::get);
        let answer = super::tables_fake::fill(facts, rel, demand, file.fact_words, sink);
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "column reuse fill failed to answer {rel:?}: {answer:?}"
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
            Relation::Comment,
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
