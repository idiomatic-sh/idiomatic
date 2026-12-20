//! DHAT heap allocation, paired parser-only comparison (REQ-LANGUAGES-4), leak-freedom,
//! linear scaling, column-crossing, and non-vacuous zero-allocation reuse proofs for `ryo_python`.
use super::contract::QuietKit;
use super::tables_fake::ColumnSink;
use crate::support::observe::Observe as _;
use crate::support::tables_fake::{self, CheckFile};
use dhat::{HeapStats, Profiler};
use ruff_python_ast::visitor::source_order;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor;
use ruff_python_ast::{Expr, Mod, PythonVersion, Stmt};
use ruff_python_parser::{Mode, ParseOptions};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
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
    /// Count of AST nodes and tokens visited so the traversal cannot be optimized away.
    elements: usize,
}

impl<'a> SourceOrderVisitor<'a> for DiscardWriter {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.elements = self.elements.saturating_add(1);
        let _seen = std::hint::black_box(stmt);
        source_order::walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.elements = self.elements.saturating_add(1);
        let _seen = std::hint::black_box(expr);
        source_order::walk_expr(self, expr);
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

/// Builds a `Demand::Columns` requesting every column of `relation`.
fn all_columns(relation: Relation) -> Demand {
    let width = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(relation)
        .len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Generates a rich Python module with `count` blocks exercising non-tree catalog relations plus
/// `indent-region`.
fn rich_python(count: usize) -> String {
    let mut text = String::from(
        "from __future__ import annotations\nimport os\nimport sys\nfrom typing import Any\n\n",
    );
    for idx in 0..count {
        let prev = idx.saturating_sub(1);
        let written = write!(
            text,
            "# block {idx}\nimport math as math_{idx}\nclass Base_{idx}:\n    pass\n\ndef deco_{idx}(fn: 'Any') -> 'Any':\n    return fn\n\n@deco_{idx}\nclass Item_{idx}(Base_{idx}):\n    label: 'str' = 'v_{idx}'\n    raw: bytes = b'raw_{idx}'\n    def run(self, x: int = {idx}, y: str = 'ok') -> str:\n        msg = 'hello %s' % y\n        fmt = 'item {{0}}'.format(x)\n        fmsg = f'val={{x}}'\n        total = x + {idx}\n        if total > {prev}:\n            return msg + fmt + fmsg\n        return self.label\n\n",
        );
        assert_eq!(written, Ok(()), "writing rich python to String cannot fail");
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

/// Collects sorted `.py` sample files from `tests/fixtures/allocation/`.
fn allocation_samples(fixtures_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = std::fs::read_dir(fixtures_dir)
        .map_err(|err| format!("read {}: {err}", fixtures_dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let item = entry.map_err(|err| format!("read entry: {err}"))?;
        let path = item.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("py") {
            paths.push(path);
        }
    }
    paths.sort();
    assert!(
        !paths.is_empty(),
        "tests/fixtures/allocation must contain at least one .py sample"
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
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut called = false;
    let mut rows_written = 0_usize;
    tables_fake::check_file(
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
    .map_err(|err| format!("allocation walk failed for {path}: {err:?}"))?;
    assert!(called, "visit callback did not run for {path}");
    Ok(rows_written)
}

/// Paired parser-only (`ruff_python_parser::parse_unchecked` + `SourceOrderVisitor` into
/// `DiscardWriter`) vs full `WalkUseCase` comparison (REQ-LANGUAGES-4, decision 11):
/// 3 paired warm-ups followed by two separate windows of 20 serial traversals per sample.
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
            let options =
                ParseOptions::from(Mode::Module).with_target_version(PythonVersion::latest());
            let parsed = ruff_python_parser::parse_unchecked(text, options);
            let mut discard = DiscardWriter::default();
            if let Mod::Module(module) = parsed.syntax() {
                discard.visit_body(&module.body);
            }
            for token in parsed.tokens() {
                discard.elements = discard.elements.saturating_add(1);
                let _tok = std::hint::black_box(token);
            }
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
        // Walk parses with ruff_python_parser plus allocates at most a small constant number of
        // per-file AST-borrowing scratch Vecs (`nodes`, `open`, `fields`) and any embedded
        // string-annotation parses; assert tightly bounded overhead relative to parser blocks.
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
    /// Source text to walk.
    src: &'a str,
    /// Whether to record fill-only DHAT delta.
    measure: bool,
}

/// Snapshots the top `width` recycled spare column buffers' `(ptr, capacity)` before a fill.
fn pooled_column_ptrs(sink: &ColumnSink, width: usize) -> Vec<(*const CellWord, usize)> {
    sink.spare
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

/// Walks one distinct file and fills a single catalog `rel`, optionally measuring fill-only DHAT
/// stats (both cold first fill that lazily initializes `TypedIndex` and warm second fill on the
/// same file) and asserting column buffer pointer+capacity reuse.
fn fill_one_relation<R>(
    reader: &mut R,
    bufs: &mut ReuseBuffers,
    rel: Relation,
    probe: ProbeFile<'_>,
) -> Result<(usize, u64, u64, usize, bool), String>
where
    R: NumberedReader,
{
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(probe.path),
            file: probe.file_id,
            source: ByteSlice::from(probe.src.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let width = ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len();
    let demand = all_columns(rel);
    let mut called = false;
    let mut rows = 0_usize;
    let mut cold_fill_blocks = 0_u64;
    let mut warm_fill_blocks = 0_u64;
    let mut warm_fill_retained = 0_usize;
    let mut columns_reused = false;
    tables_fake::check_file(
        reader,
        visit,
        &mut bufs.symbols,
        ColumnReuse::CatalogReuse(CatalogReuse {
            called: &mut called,
            columns_reused: &mut columns_reused,
            rows: &mut rows,
            width,
            probe: &probe,
            sink: &mut bufs.sink,
            rel,
            demand,
            cold_fill_blocks: &mut cold_fill_blocks,
            warm_fill_blocks: &mut warm_fill_blocks,
            warm_fill_retained: &mut warm_fill_retained,
        }),
    )
    .map_err(|err| format!("reuse visit failed for {rel:?} ({}): {err:?}", probe.path))?;
    assert!(called, "reuse visit callback did not run for {rel:?}");
    Ok((
        rows,
        cold_fill_blocks,
        warm_fill_blocks,
        warm_fill_retained,
        columns_reused,
    ))
}

/// Walks one distinct file and fills Python's named `indent-region` relation, optionally measuring
/// fill-only DHAT stats and column buffer pointer+capacity identity.
fn fill_one_indent_region<R>(
    reader: &mut R,
    bufs: &mut ReuseBuffers,
    named: &[&FileRelation],
    probe: ProbeFile<'_>,
) -> Result<(usize, u64, usize), String>
where
    R: NumberedReader,
{
    let walk_req = WalkRequest {
        path: SourcePath::from(probe.path),
        file: probe.file_id,
        source: ByteSlice::from(probe.src.as_bytes()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let width = named.first().map_or(0, |decl| decl.columns.len());
    let mut called = false;
    let mut rows = 0_usize;
    let mut fill_blocks = 0_u64;
    let mut fill_retained = 0_usize;
    let mut columns_reused = false;
    tables_fake::check_file(
        reader,
        visit,
        &mut bufs.symbols,
        ColumnReuse::NamedReuse(NamedReuse {
            called: &mut called,
            columns_reused: &mut columns_reused,
            rows: &mut rows,
            width,
            probe: &probe,
            sink: &mut bufs.sink,
            named,
            fill_blocks: &mut fill_blocks,
            fill_retained: &mut fill_retained,
        }),
    )
    .map_err(|err| format!("indent-region reuse visit failed ({}): {err:?}", probe.path))?;
    assert!(called, "indent-region reuse callback did not run");
    if probe.measure {
        assert!(
            columns_reused,
            "indent-region fill must reuse every pooled column buffer without reallocating"
        );
    }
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
    let demand = all_columns(Relation::Defines);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("negative_control.py"),
            file: FileId::from(99_u32),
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
    tables_fake::check_file(
        reader,
        visit,
        symbols,
        FreshColumns {
            control_called: &mut control_called,
            control_blocks: &mut control_blocks,
            control_rows: &mut control_rows,
            demand,
        },
    )
    .map_err(|err| format!("negative control visit failed: {err:?}"))?;
    assert!(control_called, "negative control callback did not run");
    assert!(
        control_rows >= 32,
        "negative control should emit >= 32 Defines rows, got {control_rows}"
    );
    assert!(
        control_blocks > 0,
        "negative control with NonReusingSink must allocate column blocks (got 0)"
    );
    Ok(())
}

/// Checks exact 0-allocation column reuse across representative catalog relations on distinct files.
fn check_catalog_column_reuse<R>(
    reader: &mut R,
    bufs: &mut ReuseBuffers,
    warmup_source: &str,
    first_source: &str,
    second_source: &str,
) -> Result<(), String>
where
    R: NumberedReader,
{
    let checked_relations = [
        Relation::Defines,
        Relation::Function,
        Relation::Parameter,
        Relation::Annotates,
        Relation::Assigns,
        Relation::Comment,
        Relation::Decorates,
        Relation::Inherits,
        Relation::Reference,
        Relation::Scope,
        Relation::StaticCall,
        Relation::CallArgument,
        Relation::Resolves,
        Relation::StaticImport,
        Relation::StandardLibraryImport,
        Relation::StringLiteral,
        Relation::BytesLiteral,
        Relation::NumericLiteral,
        Relation::InterpolatedStringLiteral,
        Relation::FunctionTerminal,
        Relation::Identifier,
        Relation::QualifiedName,
        Relation::SourceLocation,
    ];
    for &rel in &checked_relations {
        let (warm_rows, _, _, _, _) = fill_one_relation(
            reader,
            bufs,
            rel,
            ProbeFile {
                path: "warmup.py",
                file_id: FileId::from(0_u32),
                src: warmup_source,
                measure: false,
            },
        )?;
        let (first_rows, _, _, _, _) = fill_one_relation(
            reader,
            bufs,
            rel,
            ProbeFile {
                path: "first.py",
                file_id: FileId::from(1_u32),
                src: first_source,
                measure: false,
            },
        )?;
        let (second_rows, cold_blocks, warm_blocks, warm_retained, columns_reused) =
            fill_one_relation(
                reader,
                bufs,
                rel,
                ProbeFile {
                    path: "second.py",
                    file_id: FileId::from(2_u32),
                    src: second_source,
                    measure: true,
                },
            )?;
        assert!(
            warm_rows > 0 && first_rows > 0 && second_rows > first_rows,
            "relation {rel:?} must emit strictly growing positive rows (warm={warm_rows}, first={first_rows}, second={second_rows})"
        );
        assert!(
            columns_reused,
            "second distinct file fill for {rel:?} must reuse every pooled column buffer without reallocating (rows={second_rows})"
        );
        assert!(
            cold_blocks <= 4,
            "cold first fill for {rel:?} allocated {cold_blocks} blocks (expected at most 4 for lazy TypedIndex)"
        );
        assert_eq!(
            warm_blocks, 0,
            "warm second fill for {rel:?} allocated {warm_blocks} heap blocks (rows={second_rows})"
        );
        assert_eq!(
            warm_retained, 0,
            "warm second fill for {rel:?} retained {warm_retained} bytes"
        );
    }
    Ok(())
}

/// Checks that filling a second, distinct file reuses every pooled column buffer with zero column
/// reallocations and zero retained heap growth across catalog relations plus `indent-region`, and
/// verifies a non-reusing sink allocates blocks.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let decls = walk.named_declarations();
    let indent_decl = decls
        .first()
        .ok_or_else(|| "python must declare indent-region".to_owned())?;
    let named = [indent_decl];

    let warmup_source = rich_python(48);
    let first_source = rich_python(16);
    let second_source = rich_python(32);

    let mut reader = walk.open();
    let mut bufs = ReuseBuffers::new();

    check_catalog_column_reuse(
        &mut reader,
        &mut bufs,
        &warmup_source,
        &first_source,
        &second_source,
    )?;

    // Named `indent-region` relation reuse across distinct files.
    let (warm_i, _, _) = fill_one_indent_region(
        &mut reader,
        &mut bufs,
        &named,
        ProbeFile {
            path: "warm_indent.py",
            file_id: FileId::from(10_u32),
            src: &warmup_source,
            measure: false,
        },
    )?;
    let (first_i, _, _) = fill_one_indent_region(
        &mut reader,
        &mut bufs,
        &named,
        ProbeFile {
            path: "first_indent.py",
            file_id: FileId::from(11_u32),
            src: &first_source,
            measure: false,
        },
    )?;
    let (second_i, indent_blocks, indent_retained) = fill_one_indent_region(
        &mut reader,
        &mut bufs,
        &named,
        ProbeFile {
            path: "second_indent.py",
            file_id: FileId::from(12_u32),
            src: &second_source,
            measure: true,
        },
    )?;
    assert!(
        warm_i > 0 && first_i > 0 && second_i > first_i,
        "indent-region must emit strictly growing positive rows (warm={warm_i}, first={first_i}, second={second_i})"
    );
    assert!(
        indent_blocks <= 1,
        "second file indent-region fill allocated {indent_blocks} blocks (expected at most 1 for the return Vec)"
    );
    assert_eq!(
        indent_retained, 0,
        "second file indent-region fill retained {indent_retained} bytes"
    );

    check_non_reusing_negative_control(&mut reader, &mut bufs.symbols, &second_source)?;
    Ok(())
}

/// Checks that `TableFill::take` and `TableFill::column` are crossed once per requested column and
/// never once per row (REQ-LANGUAGES-4).
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Result<(), String> {
    let source = rich_python(40);
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let expected_cols = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(Relation::Defines)
        .len();
    let demand = all_columns(Relation::Defines);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("columns.py"),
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
    tables_fake::check_file(
        &mut reader,
        visit,
        &mut symbols,
        ColumnReuse::Count(ColumnCount {
            called: &mut called,
            sink: &mut sink,
            demand,
        }),
    )
    .map_err(|err| format!("column crossing check failed: {err:?}"))?;
    assert!(called, "column crossing callback did not run");
    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert!(
        row_count >= 160,
        "expected >= 160 Defines rows across 40 blocks, got {row_count}"
    );
    assert_eq!(
        sink.takes, expected_cols,
        "fill must call take() once per column ({expected_cols}), never once per row ({row_count})"
    );
    assert_eq!(
        sink.puts, expected_cols,
        "fill must call column() once per column ({expected_cols}), never once per row ({row_count})"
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
        small_blocks > 0 && large_blocks <= small_blocks.saturating_mul(5).saturating_add(32),
        "allocation blocks grew super-linearly: small={small_blocks}, large={large_blocks}"
    );
    assert!(
        small_bytes > 0 && large_bytes <= small_bytes.saturating_mul(5).saturating_add(4096),
        "allocation bytes grew super-linearly: small={small_bytes}, large={large_bytes}"
    );
}

/// Maximum permitted syntax-only peak heap multiplier over a ~290 KB Python module
/// (measured ~59.42x after Wave C2b-1b lazy `LexicalModel`, dead `of_token` removal, and
/// syntax-only drop-AST-before-embed; pinned at 74x with ~24% headroom, down from 108x).
const PARSE_MEMORY_MAX_MULTIPLIER: u32 = 74;

/// Enforces the uniform syntax-only parse-memory multiplier contract on a ~250 KB Python module.
fn check_parse_memory_budget(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) {
    let source = rich_python(650);
    let report = {
        let _peak_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, language, |_| {
            HeapBytes::from(HeapStats::get().max_bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("parse_memory.py"),
            source: ByteSlice::from(source.as_bytes()),
            max_multiplier: ParseMemoryMultiplier::from(PARSE_MEMORY_MAX_MULTIPLIER),
        })
    };
    assert!(
        matches!(report, Ok(ok) if usize::from(ok.element_count) > 0),
        "python parse-memory multiplier contract failed: {report:?}",
    );
}

/// Maximum retained live scratch heap bytes after walking a large file followed by a tiny file.
const SCRATCH_SHRINK_MAX_RETAINED_BYTES: usize = 512 * 1024;

/// Verifies the Shield C high-water scratch shrink contract and C2 naming routing contract.
fn check_scratch_shrink_and_naming(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) {
    let large_source = rich_python(650);
    let tiny_source = b"def greet(name: str) -> str:\n    return name\n";
    let routing =
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, language, |_| {
            HeapBytes::from(0_usize)
        })
        .check_naming_routing(
            SourcePath::from("routing.py"),
            SourcePath::from("routing.unknown"),
            ByteSlice::from(tiny_source.as_slice()),
        );
    assert!(
        routing.is_ok(),
        "python naming routing contract failed: {routing:?}"
    );
    let report = {
        let _shrink_profiler = Profiler::builder().testing().build();
        ryo_language::walk::concepts::parse_memory::factory::new(QuietKit, language, |_| {
            HeapBytes::from(HeapStats::get().curr_bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("shrink.py"),
            large_source: ByteSlice::from(large_source.as_bytes()),
            tiny_source: ByteSlice::from(tiny_source.as_slice()),
            max_retained_bytes: HeapBytes::from(SCRATCH_SHRINK_MAX_RETAINED_BYTES),
        })
    };
    assert!(
        matches!(report, Ok(ok) if usize::from(ok.large_elements) > 0),
        "python scratch high-water shrink contract failed: {report:?}"
    );
}

/// Runs the DHAT paired parser comparison, zero-allocation reuse, column-crossing, leak-freedom,
/// and linear allocation scaling proofs on `language`.
pub(crate) fn allocations_of_linked(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    manifest_dir: &str,
) {
    let profiler = Profiler::builder().testing().build();
    let fixtures_dir = Path::new(manifest_dir).join("tests/fixtures/allocation");
    let samples = match allocation_samples(&fixtures_dir) {
        Ok(samples) => samples,
        Err(err) => {
            assert!(err.is_empty(), "failed to load allocation fixtures: {err}");
            return;
        }
    };

    let reuse_result = a_second_files_fill_allocates_no_column(language);
    assert_eq!(reuse_result, Ok(()), "column reuse proof failed");

    let crossing_result = a_fill_crosses_once_per_column_and_never_per_row(language);
    assert_eq!(crossing_result, Ok(()), "column crossing proof failed");

    let paired_result = paired_allocation_comparison(language, &samples);
    assert_eq!(paired_result, Ok(()), "paired allocation comparison failed");

    // End-of-process leak check and N vs 4N linear scaling across all answered non-tree relations.
    let before_lifecycle = HeapStats::get();
    {
        let walk = language.as_ref().walk.as_ref();
        let answered = non_tree_answered(language);
        let small_source = rich_python(16);
        let large_source = rich_python(64);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let mut sink = ColumnSink::default();

        for (name, bytes) in [
            ("warmup_large.py", large_source.as_bytes()),
            ("warmup_small.py", small_source.as_bytes()),
            ("warmup_large2.py", large_source.as_bytes()),
            ("warmup_small2.py", small_source.as_bytes()),
        ] {
            let warmed =
                walk_and_fill(&mut reader, &answered, &mut symbols, &mut sink, name, bytes);
            assert!(warmed.is_ok(), "warmup failed: {warmed:?}");
        }

        let before_small = HeapStats::get();
        let small_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "small.py",
            small_source.as_bytes(),
        );
        let after_small = HeapStats::get();

        let before_large = HeapStats::get();
        let large_rows = walk_and_fill(
            &mut reader,
            &answered,
            &mut symbols,
            &mut sink,
            "large.py",
            large_source.as_bytes(),
        );
        let after_large = HeapStats::get();

        assert!(
            matches!((&small_rows, &large_rows), (Ok(small_count), Ok(large_count)) if *small_count > 0 && *large_count > *small_count),
            "walk_and_fill must produce positive rows scaling with input size: small={small_rows:?} large={large_rows:?}"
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
        "end-of-process leak detected: {} live blocks remained after dropping all worker state",
        after_lifecycle
            .curr_blocks
            .saturating_sub(before_lifecycle.curr_blocks)
    );
    drop(profiler);
    check_parse_memory_budget(language);
    check_scratch_shrink_and_naming(language);
}

/// Verify the selected relation output while the provider lends this file.
struct ColumnCount<'a> {
    /// Whether the reader lent this file.
    called: &'a mut bool,
    /// Output columns retained between calls.
    sink: &'a mut ColumnSink,
    /// Selected relation columns.
    demand: Demand,
}
impl ColumnCount<'_> {
    /// Count crossings at the table boundary.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self {
            called,
            sink,
            demand,
        } = self;
        *called = true;
        sink.recycle();
        let answer = tables_fake::fill(facts, Relation::Defines, &demand, file.fact_words, sink);
        assert!(
            answer == FactAnswer::Answered(super::relations::all_columns_extent(Relation::Defines)),
            "column crossing fill must answer: {answer:?}"
        );
    }
}

/// Verify the selected relation output while the provider lends this file.
struct FreshColumns<'a> {
    /// Observed control called.
    control_called: &'a mut bool,
    /// Observed control blocks.
    control_blocks: &'a mut u64,
    /// Observed control rows.
    control_rows: &'a mut usize,
    /// Selected relation columns.
    demand: Demand,
}
impl CheckFile for FreshColumns<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _syms: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            control_called,
            control_blocks,
            control_rows,
            demand,
        } = self;
        *control_called = true;
        let mut non_reusing = NonReusingSink::default();
        let before = HeapStats::get();
        let answer = tables_fake::fill(
            facts,
            Relation::Defines,
            &demand,
            file.fact_words,
            &mut non_reusing,
        );
        let after = HeapStats::get();
        assert!(
            answer == FactAnswer::Answered(super::relations::all_columns_extent(Relation::Defines)),
            "negative control fill must answer: {answer:?}"
        );
        *control_blocks = after.total_blocks.saturating_sub(before.total_blocks);
        *control_rows = non_reusing.columns.first().map_or(0, Vec::len);
    }
}

/// Verify the selected relation output while the provider lends this file.
struct NamedReuse<'a> {
    /// Whether the reader lent this file.
    called: &'a mut bool,
    /// Observed columns reused.
    columns_reused: &'a mut bool,
    /// Emitted row count.
    rows: &'a mut usize,
    /// Independent output column count.
    width: usize,
    /// Input and measurement mode.
    probe: &'a ProbeFile<'a>,
    /// Output columns retained between calls.
    sink: &'a mut ColumnSink,
    /// Observed named.
    named: &'a [&'a FileRelation],
    /// Observed fill blocks.
    fill_blocks: &'a mut u64,
    /// Observed fill retained.
    fill_retained: &'a mut usize,
}
impl NamedReuse<'_> {
    /// Compare named columns with the warm pool.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self {
            called,
            columns_reused,
            rows,
            width,
            probe,
            sink,
            named,
            fill_blocks,
            fill_retained,
        } = self;
        *called = true;
        sink.recycle();
        let pooled = pooled_column_ptrs(sink, width);
        let req = NamedRequest {
            relations: named,
            words: file.named_words,
        };
        let answers = tables_fake::named(facts, req, &mut [&mut *sink]);
        assert!(
            matches!(answers.as_slice(), [Ok(FileRows::Complete)]),
            "indent-region fill must return a single Ok(FileRows::Complete)"
        );
        let cold_reused = columns_matched_pool(sink, &pooled, width);
        if probe.measure {
            sink.recycle();
            let warm_pooled = pooled_column_ptrs(sink, width);
            let warm_req = NamedRequest {
                relations: named,
                words: file.named_words,
            };
            let before_warm = HeapStats::get();
            let warm_answers = tables_fake::named(facts, warm_req, &mut [&mut *sink]);
            let warm_complete = matches!(warm_answers.as_slice(), [Ok(FileRows::Complete)]);
            drop(warm_answers);
            let after_warm = HeapStats::get();
            assert!(
                warm_complete,
                "warm indent-region fill must return a single Ok(FileRows::Complete)"
            );
            *columns_reused = cold_reused && columns_matched_pool(sink, &warm_pooled, width);
            *fill_blocks = after_warm
                .total_blocks
                .saturating_sub(before_warm.total_blocks);
            *fill_retained = after_warm.curr_bytes.saturating_sub(before_warm.curr_bytes);
        } else {
            *columns_reused = cold_reused;
        }
        *rows = sink.columns.first().map_or(0, Vec::len);
    }
}

/// Verify the selected relation output while the provider lends this file.
struct CatalogReuse<'a> {
    /// Whether the reader lent this file.
    called: &'a mut bool,
    /// Observed columns reused.
    columns_reused: &'a mut bool,
    /// Emitted row count.
    rows: &'a mut usize,
    /// Independent output column count.
    width: usize,
    /// Input and measurement mode.
    probe: &'a ProbeFile<'a>,
    /// Output columns retained between calls.
    sink: &'a mut ColumnSink,
    /// Relation under measurement.
    rel: Relation,
    /// Selected relation columns.
    demand: Demand,
    /// Observed cold fill blocks.
    cold_fill_blocks: &'a mut u64,
    /// Observed warm fill blocks.
    warm_fill_blocks: &'a mut u64,
    /// Observed warm fill retained.
    warm_fill_retained: &'a mut usize,
}
impl CatalogReuse<'_> {
    /// Measure retained columns across catalog reads.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self {
            called,
            columns_reused,
            rows,
            width,
            probe,
            sink,
            rel,
            demand,
            cold_fill_blocks,
            warm_fill_blocks,
            warm_fill_retained,
        } = self;
        *called = true;
        sink.recycle();
        let pooled = pooled_column_ptrs(sink, width);
        let before_cold = HeapStats::get();
        let answer = tables_fake::fill(facts, rel, &demand, file.fact_words, &mut *sink);
        let after_cold = HeapStats::get();
        assert!(
            answer == FactAnswer::Answered(super::relations::all_columns_extent(rel)),
            "column reuse fill did not answer {rel:?}: {answer:?}"
        );
        let cold_reused = columns_matched_pool(sink, &pooled, width);
        *rows = sink.columns.first().map_or(0, Vec::len);
        if probe.measure {
            *cold_fill_blocks = after_cold
                .total_blocks
                .saturating_sub(before_cold.total_blocks);
            sink.recycle();
            let warm_pooled = pooled_column_ptrs(sink, width);
            let before_warm = HeapStats::get();
            let warm_answer = tables_fake::fill(facts, rel, &demand, file.fact_words, &mut *sink);
            let after_warm = HeapStats::get();
            assert!(
                warm_answer == FactAnswer::Answered(super::relations::all_columns_extent(rel)),
                "warm reuse fill did not answer {rel:?}: {warm_answer:?}"
            );
            *columns_reused = cold_reused && columns_matched_pool(sink, &warm_pooled, width);
            *warm_fill_blocks = after_warm
                .total_blocks
                .saturating_sub(before_warm.total_blocks);
            *warm_fill_retained = after_warm.curr_bytes.saturating_sub(before_warm.curr_bytes);
        } else {
            *columns_reused = cold_reused;
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct AllRows<'a> {
    /// Whether the reader lent this file.
    called: &'a mut bool,
    /// Observed rows written.
    rows_written: &'a mut usize,
    /// Output columns retained between calls.
    sink: &'a mut ColumnSink,
    /// Observed answered.
    answered: &'a [Relation],
}
impl CheckFile for AllRows<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _syms: &mut Symbols,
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
            let demand = all_columns(rel);
            let answer = tables_fake::fill(facts, rel, &demand, file.fact_words, sink);
            assert!(
                answer == FactAnswer::Answered(super::relations::all_columns_extent(rel)),
                "allocation fill did not answer {rel:?}: {answer:?}"
            );
            *rows_written = rows_written.saturating_add(sink.columns.first().map_or(0, Vec::len));
        }
    }
}

/// Distinct inputs for the same file-delivery assertion.
enum ColumnReuse<'a> {
    /// Check one crossing per column.
    Count(ColumnCount<'a>),
    /// Compare named columns with the warm pool.
    NamedReuse(NamedReuse<'a>),
    /// Measure retained columns across catalog reads.
    CatalogReuse(CatalogReuse<'a>),
}
impl CheckFile for ColumnReuse<'_> {
    fn inspect(
        self,
        mut file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        match self {
            Self::Count(probe) => probe.inspect(&mut file, facts),
            Self::NamedReuse(probe) => probe.inspect(&mut file, facts),
            Self::CatalogReuse(probe) => probe.inspect(&mut file, facts),
        }
    }
}
