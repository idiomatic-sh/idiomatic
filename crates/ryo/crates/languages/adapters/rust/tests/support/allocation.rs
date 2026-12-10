//! DHAT allocation and leak-freedom checks for `idiomatic-sh-ryo-rust`:
//! verifies both retained heap freedom (`curr_bytes`, `curr_blocks`) and bounded total
//! allocation scaling (`total_blocks`, `total_bytes`) across repeated walks and fills.

use super::contract::{EmptyProject, QuietKit, all_columns};
use super::growth::generated_module;
use super::tables_fake::ColumnSink;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, Coverage, FieldRequest, FileId, FileTree,
    LanguageConnection, LanguageNaming, NoteRequest, Relation, RelationNeeds, SourcePath, Symbols,
    VisitRequest, WalkRequest,
};
use std::path::Path;

/// Runs one file walk + full catalog fill reusing `reader`, `tree`, `symbols`, and `sink`.
fn walk_and_fill(
    reader: &mut dyn ryo_language::NumberedReader,
    answered: &[Relation],
    tree: &mut FileTree,
    symbols: &mut Symbols,
    sink: &mut ColumnSink,
    path: &str,
    source: &[u8],
) -> Result<usize, String> {
    let project = EmptyProject::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(answered),
        named: &[],
        project: &project,
    };
    let mut rows_written = 0_usize;
    reader
        .visit(visit, tree, symbols, &mut |file, _syms| {
            for &rel in answered {
                sink.recycle();
                let demand = all_columns(CatalogService.kinds(rel).len());
                drop(file.facts.fill(rel, &demand, file.fact_words, sink));
                rows_written += sink.columns.first().map_or(0, Vec::len);
            }
        })
        .map_err(|err| format!("allocation walk failed for {path}: {err:?}"))?;
    Ok(rows_written)
}

/// Checks that filling a second file reuses pooled column buffers with zero retained heap growth
/// and zero extra column allocations during fill.
fn a_second_files_fill_allocates_no_column(
    linked: &LanguageConnection,
    source: &[u8],
) -> Result<(), String> {
    let walk = linked.walk();
    let needs = [Relation::Function];
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let project = EmptyProject::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("second.rs"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    let demand = all_columns(CatalogService.kinds(Relation::Function).len());
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            sink.recycle();
            drop(
                file.facts
                    .fill(Relation::Function, &demand, file.fact_words, &mut sink),
            );
        })
        .map_err(|err| format!("warm-up visit failed: {err:?}"))?;
    sink.recycle();

    let mut fill_blocks = 0_u64;
    let mut fill_bytes = 0_u64;
    let mut fill_retained_bytes = 0_usize;
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            let before = dhat::HeapStats::get();
            drop(
                file.facts
                    .fill(Relation::Function, &demand, file.fact_words, &mut sink),
            );
            let after = dhat::HeapStats::get();
            fill_blocks = after.total_blocks.saturating_sub(before.total_blocks);
            fill_bytes = after.total_bytes.saturating_sub(before.total_bytes);
            fill_retained_bytes = after.curr_bytes.saturating_sub(before.curr_bytes);
        })
        .map_err(|err| format!("second visit failed: {err:?}"))?;
    assert_eq!(
        fill_blocks, 0,
        "second file fill should allocate zero column blocks (got {fill_blocks}, {fill_bytes} bytes)"
    );
    assert_eq!(
        fill_retained_bytes, 0,
        "second file fill should retain zero extra heap bytes"
    );
    Ok(())
}

/// Checks that `TableFill::column` is crossed once per requested column and never once per row.
fn a_fill_crosses_once_per_column_and_never_per_row(
    linked: &LanguageConnection,
) -> Result<(), String> {
    let source = generated_module(40);
    let walk = linked.walk();
    let needs = [Relation::Function];
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();
    let project = EmptyProject::default();
    let expected_cols = CatalogService.kinds(Relation::Function).len();
    let demand = all_columns(expected_cols);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("columns.rs"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            sink.recycle();
            drop(
                file.facts
                    .fill(Relation::Function, &demand, file.fact_words, &mut sink),
            );
        })
        .map_err(|err| format!("column crossing check failed: {err:?}"))?;
    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert_eq!(row_count, 40, "expected 40 function rows");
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

/// Runs all DHAT leak-freedom and allocation-scaling checks.
pub(super) fn run(manifest_dir: &str) -> Result<(), String> {
    let _profiler = dhat::Profiler::builder().testing().build();
    let linked =
        ryo_rust::linked(QuietKit).map_err(|err| format!("ryo_rust::linked failed: {err}"))?;
    let fixtures_dir = Path::new(manifest_dir).join("tests/fixtures/allocation");
    let point_bytes = std::fs::read(fixtures_dir.join("point.rs"))
        .map_err(|err| format!("read allocation/point.rs: {err}"))?;
    let crlf_bytes = std::fs::read(fixtures_dir.join("crlf.rs"))
        .map_err(|err| format!("read allocation/crlf.rs: {err}"))?;

    a_second_files_fill_allocates_no_column(&linked, &point_bytes)?;
    a_fill_crosses_once_per_column_and_never_per_row(&linked)?;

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

    let small_source = generated_module(32);
    let large_source = generated_module(128);
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = ColumnSink::default();

    for (name, bytes) in [
        ("warmup_large.rs", large_source.as_bytes()),
        ("warmup_small.rs", small_source.as_bytes()),
        ("point.rs", point_bytes.as_slice()),
        ("crlf.rs", crlf_bytes.as_slice()),
        ("warmup_large2.rs", large_source.as_bytes()),
        ("warmup_small2.rs", small_source.as_bytes()),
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
        "small.rs",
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
        "large.rs",
        large_source.as_bytes(),
    )?;
    let after_large = dhat::HeapStats::get();

    assert!(
        small_rows > 0 && large_rows > small_rows,
        "walk_and_fill must produce positive rows scaling with input size"
    );
    assert_leak_free_and_linear(&before_small, &after_small, &before_large, &after_large);
    Ok(())
}
