//! Heap allocation, leak-freedom, linear scaling, and column-crossing proofs for `ryo_python`.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, ColumnNumber, ColumnSet, Demand, FieldRequest, FileId,
    FilePath, FileProject, FileTree, LanguageNaming, NoteRequest, ObservedEntries,
    ObservedEntryState, ProjectSearchScope, Relation, RelationNeeds, SourcePath, Symbols,
    VisitRequest, WalkRequest,
};

use super::table_fill::ColumnSink as ReusableSink;
use std::path::Path;

/// Empty project bridge for standalone walks.
#[derive(Clone, Debug, Default)]
struct EmptyProject {
    /// Empty search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Builds a `Demand::Columns` requesting every column of `relation`.
fn all_columns(relation: Relation) -> Demand {
    let width = CatalogService.kinds(relation).len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

use std::fmt::Write as _;

/// One source file passed to `walk_and_fill`.
#[derive(Clone, Copy)]
struct Sample<'a> {
    /// Logical source path.
    path: &'a str,
    /// Raw UTF-8 source bytes.
    source: &'a [u8],
}

/// Walks `sample` once into `tree`/`symbols` and fills `Defines` into `sink`.
fn walk_and_fill(
    reader: &mut dyn ryo_language::NumberedReader,
    tree: &mut FileTree,
    symbols: &mut Symbols,
    project: &EmptyProject,
    demand: &Demand,
    sink: &mut ReusableSink,
    sample: Sample<'_>,
) {
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(sample.path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(sample.source),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&[Relation::Defines, Relation::Resolves, Relation::Reference]),
        named: &[],
        project,
    };
    let outcome = reader.visit(request, tree, symbols, &mut |file, _symbols| {
        let _answer = file
            .facts
            .fill(Relation::Defines, demand, file.fact_words, sink);
    });
    assert!(
        outcome.is_ok(),
        "allocation sample {} failed: {outcome:?}",
        sample.path
    );
}

/// Generates a synthetic Python source file with `count` functions for scaling checks.
fn generated_python(count: usize) -> String {
    let mut text = String::from("from typing import Any\n\n");
    for idx in 0..count {
        let _written: std::fmt::Result = write!(
            text,
            "def f_{idx}(x: int, y: str = 'ok') -> int:\n    z = x + {idx}\n    return z\n\n"
        );
    }
    text
}

/// Asserts that `after_quad` scales linearly vs `after_base` and leaks no retained heap.
fn assert_linear_run_scale(
    before_base: &dhat::HeapStats,
    after_base: &dhat::HeapStats,
    after_quad: &dhat::HeapStats,
    base_runs: usize,
    quad_runs: usize,
) {
    let base_blocks = after_base
        .total_blocks
        .saturating_sub(before_base.total_blocks);
    let extra_blocks = after_quad
        .total_blocks
        .saturating_sub(after_base.total_blocks);
    let base_bytes = after_base
        .total_bytes
        .saturating_sub(before_base.total_bytes);
    let extra_bytes = after_quad
        .total_bytes
        .saturating_sub(after_base.total_bytes);
    let extra_ratio = u64::try_from(quad_runs - base_runs).unwrap_or(1_u64);
    let base_count = u64::try_from(base_runs).unwrap_or(1_u64);

    assert!(
        base_blocks > 0_u64
            && extra_blocks * base_count <= base_blocks * extra_ratio + base_count * 16_u64,
        "total_blocks must scale at most linearly across N={base_runs} vs 4N={quad_runs}: base={base_blocks} extra={extra_blocks}"
    );
    assert!(
        base_bytes > 0_u64
            && extra_bytes * base_count
                <= base_bytes * extra_ratio + base_bytes / 10_u64 + 4096_u64,
        "total_bytes must scale at most linearly across N={base_runs} vs 4N={quad_runs}: base={base_bytes} extra={extra_bytes}"
    );
    let retained_growth = after_quad.curr_bytes.saturating_sub(after_base.curr_bytes);
    assert!(
        retained_growth <= 4_096_usize,
        "worker must not leak retained heap across repeated files: base_curr={} quad_curr={} growth={retained_growth}",
        after_base.curr_bytes,
        after_quad.curr_bytes,
    );
}

/// Proves linear allocation scaling (`total_blocks` and `total_bytes`) and bounded retained heap
/// (`curr_bytes`) across N vs 4N files, plus release on drop.
fn check_leak_and_scale(language: &ryo_language::LanguageConnection) {
    let sample_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/allocation");
    let sample_bytes = std::fs::read(sample_dir.join("bindings.py"));
    assert!(
        sample_bytes.is_ok(),
        "missing allocation fixture bindings.py: {:?}",
        sample_bytes.err()
    );
    let Ok(sample_bytes) = sample_bytes else {
        return;
    };
    let demand = all_columns(Relation::Defines);
    let project = EmptyProject::default();
    let before_open = dhat::HeapStats::get();

    {
        let mut reader = language.walk().open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let mut sink = ReusableSink::default();

        // Warm up reusable worker buffers once.
        let sample = Sample {
            path: "bindings.py",
            source: &sample_bytes,
        };
        walk_and_fill(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &project,
            &demand,
            &mut sink,
            sample,
        );
        sink.recycle();

        let (base_runs, quad_runs) = (8_usize, 32_usize);
        let before_base = dhat::HeapStats::get();
        for _ in 0..base_runs {
            walk_and_fill(
                &mut *reader,
                &mut tree,
                &mut symbols,
                &project,
                &demand,
                &mut sink,
                sample,
            );
            sink.recycle();
        }
        let after_base = dhat::HeapStats::get();
        for _ in base_runs..quad_runs {
            walk_and_fill(
                &mut *reader,
                &mut tree,
                &mut symbols,
                &project,
                &demand,
                &mut sink,
                sample,
            );
            sink.recycle();
        }
        let after_quad = dhat::HeapStats::get();
        assert_linear_run_scale(&before_base, &after_base, &after_quad, base_runs, quad_runs);
    }

    let after_drop = dhat::HeapStats::get();
    assert!(
        after_drop.curr_bytes <= before_open.curr_bytes + 4_096_usize,
        "dropping worker reader and tree must release retained memory: before={} after={}",
        before_open.curr_bytes,
        after_drop.curr_bytes,
    );
}

/// Proves input-size scaling (N vs 4N functions) stays bounded in both `total_blocks` and `total_bytes`.
fn check_input_size_scale(language: &ryo_language::LanguageConnection) {
    let small = generated_python(40_usize);
    let large = generated_python(160_usize);
    let demand = all_columns(Relation::Defines);
    let project = EmptyProject::default();

    let measure = |path: &str, bytes: &[u8]| -> (u64, u64) {
        let mut reader = language.walk().open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let mut sink = ReusableSink::default();
        // Warm up reusable worker buffers at this size so both sizes are measured in steady state.
        walk_and_fill(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &project,
            &demand,
            &mut sink,
            Sample {
                path,
                source: bytes,
            },
        );
        sink.recycle();
        let before = dhat::HeapStats::get();
        walk_and_fill(
            &mut *reader,
            &mut tree,
            &mut symbols,
            &project,
            &demand,
            &mut sink,
            Sample {
                path,
                source: bytes,
            },
        );
        let after = dhat::HeapStats::get();
        (
            after.total_blocks.saturating_sub(before.total_blocks),
            after.total_bytes.saturating_sub(before.total_bytes),
        )
    };

    let (small_blocks, small_bytes) = measure("small.py", small.as_bytes());
    let (large_blocks, large_bytes) = measure("large.py", large.as_bytes());

    assert!(
        small_blocks > 0_u64 && large_blocks <= small_blocks.saturating_mul(5_u64),
        "4x larger file should not allocate super-linearly in blocks: small={small_blocks} large={large_blocks}"
    );
    assert!(
        small_bytes > 0_u64 && large_bytes <= small_bytes.saturating_mul(5_u64),
        "4x larger file should not allocate super-linearly in bytes: small={small_bytes} large={large_bytes}"
    );
}

/// Proves a fill crosses `TableFill` once per column (never per row) and a second file's fill
/// allocates zero column vectors when reusing capacity.
fn check_column_crossing_and_reuse(language: &ryo_language::LanguageConnection) {
    let source = generated_python(30_usize);
    let demand = all_columns(Relation::Defines);
    let width = CatalogService.kinds(Relation::Defines).len();
    let project = EmptyProject::default();
    let mut reader = language.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = ReusableSink::default();

    // First file: crosses once per column (never per row).
    walk_and_fill(
        &mut *reader,
        &mut tree,
        &mut symbols,
        &project,
        &demand,
        &mut sink,
        Sample {
            path: "first.py",
            source: source.as_bytes(),
        },
    );
    let row_count = sink.columns.first().map_or(0_usize, Vec::len);
    assert!(
        row_count >= 30_usize,
        "expected >= 30 Defines rows, got {row_count}"
    );
    assert_eq!(
        sink.takes, width,
        "a fill crosses take() once per column ({width}), never per row ({row_count})"
    );
    assert_eq!(
        sink.puts, width,
        "a fill crosses column() once per column ({width}), never per row ({row_count})"
    );

    // Second file with recycled column vectors: zero allocations during the fill call itself.
    sink.recycle();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("second.py"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(source.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&[Relation::Defines]),
        named: &[],
        project: &project,
    };
    let mut fill_blocks = u64::MAX;
    let outcome = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        // Warm up the fill once so dictionary/model buffers reach steady state, then measure second fill.
        let _first = file
            .facts
            .fill(Relation::Defines, &demand, file.fact_words, &mut sink);
        sink.recycle();
        let before = dhat::HeapStats::get().total_blocks;
        let _second = file
            .facts
            .fill(Relation::Defines, &demand, file.fact_words, &mut sink);
        let after = dhat::HeapStats::get().total_blocks;
        fill_blocks = after.saturating_sub(before);
    });
    assert!(outcome.is_ok(), "second file walk failed: {outcome:?}");
    assert_eq!(
        fill_blocks, 0_u64,
        "a second fill reusing column vectors must allocate zero heap blocks, got {fill_blocks}"
    );
}

/// Runs the DHAT allocation, leak-freedom, scaling, and reuse checks on `language`.
pub(crate) fn allocations_of_linked(
    language: &ryo_language::LanguageConnection,
    _manifest_dir: &str,
) {
    let _profiler = dhat::Profiler::builder().testing().build();
    check_leak_and_scale(language);
    check_input_size_scale(language);
    check_column_crossing_and_reuse(language);
}
