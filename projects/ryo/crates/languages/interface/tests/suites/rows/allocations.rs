//! Pooled fills reuse their columns across visits.
use crate::author_fixture;
use crate::fill_fixture::PooledFillWalk;
use crate::store_table;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{ByteSlice, SourcePath};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::types::{
    FactAnswer, FieldRequest, FillDemand, FillExtent, LanguageNaming, NoteRequest, VisitRequest,
    WalkRequest, WordRequest,
};
use crate::subject::walk::concepts::numbered::interface::NumberedServicePort as _;
use crate::visit_fixture::Bound;
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::Demand;
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::{CellWord, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::ops::RangeInclusive;

/// Base file count `N` compared against `4N` files.
const BASE_FILES: usize = 8;
/// Fill mode measured by `MeasuringConsumer`.
#[derive(Clone, Copy)]
enum MeasureMode {
    /// Whole-relation `Relation::Function` fill under `Demand::Exists`.
    WholeFunction,
    /// Keyed `Relation::TokenLink` fill under `Demand::Key` on column 0 (`Source`).
    KeyedTokenLink,
    /// Partial `Relation::Function` fill verifying first-only partial report allocation.
    PartialFunction,
}

/// Consumer measuring DHAT heap blocks allocated inside `facts.fill` over a pooled `WorkerFiller`.
struct MeasuringConsumer<'s, T>
where
    T: Tables,
{
    /// Pooled worker store.
    store: &'s mut T,
    /// Prepared shapes `(Function, TokenLink)`.
    shapes: [&'s T::Prepared; 2],
    /// Active fill mode.
    mode: MeasureMode,
    /// File id of the file currently being visited.
    current_file: FileId,
    /// Cumulative blocks allocated during `facts.fill`.
    fill_blocks: u64,
    /// Cumulative rows verified via borrowed column reads.
    verified_rows: usize,
}

impl<T> NumberedConsumer for MeasuringConsumer<'_, T>
where
    T: Tables,
{
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<T: Tables, F: FactSource> ConsumeServicePort for Bound<'_, MeasuringConsumer<'_, T>, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, facts) = self;
        let (relation, shape, demand, expected_rows) = match receiver.mode {
            MeasureMode::WholeFunction | MeasureMode::PartialFunction => (
                Relation::Function,
                receiver.shapes[0],
                Demand::Exists,
                3_usize,
            ),
            MeasureMode::KeyedTokenLink => {
                let key = CellWord::from(u64::from(
                    crate::visit_fixture::cells()
                        .node_id(receiver.current_file, Position::from(2_u32)),
                ));
                let demand = Demand::Key {
                    column: 0_u32.into(),
                    key,
                };
                (Relation::TokenLink, receiver.shapes[1], demand, 1_usize)
            }
        };
        let mut filler = receiver.store.write_filled(shape);
        let before = crate::blocks();
        let writer = F::Fill::from((&mut *facts, &mut filler));
        let ans = match &demand {
            Demand::Columns(columns) => writer.fill_columns(relation, columns, file.fact_words),
            Demand::Exists => writer.fill_exists(relation, file.fact_words),
            Demand::Key { column, key } => {
                writer.fill_key(relation, *column, *key, file.fact_words)
            }
        };
        receiver.fill_blocks += crate::blocks() - before;
        match (receiver.mode, ans) {
            (MeasureMode::PartialFunction, FactAnswer::Partial(partial)) => {
                assert_eq!(partial.cause.as_ref(), "first partial report");
            }
            (
                MeasureMode::WholeFunction | MeasureMode::KeyedTokenLink,
                FactAnswer::Answered(FillExtent::Asked),
            ) => {}
            (_, other) => panic!("unexpected fill answer: {other:?}"),
        }
        let slot = filler.filled().expect("validated fill");
        let table = receiver.store.bound(&slot);
        let reader = receiver.store.read(&table);
        assert_eq!(reader.rows(), RowCount::from(expected_rows), "row count");
        let _id = reader.column(0_u32.into()).at(RowNumber::from(0_u32));
        receiver.verified_rows += usize::from(reader.rows());
        drop(slot);
        receiver.store.release(table);
    }
}

/// Runs a pooled-fill batch across N and 4N files, verifying zero column allocations and zero retained-heap growth.
fn assert_pooled_mode_bounds(
    run_batch: &mut impl FnMut(MeasureMode, &'static str, RangeInclusive<usize>) -> (u64, usize),
    mode: MeasureMode,
    rows_per_file: usize,
    label: &str,
) {
    let quad_files = BASE_FILES * 4_usize;
    let _warmup = run_batch(mode, "warmup.lang", 0..=0);
    let live_before = crate::live_bytes();
    let (base_blocks, base_rows) = run_batch(mode, "batch_n.lang", 1..=BASE_FILES);
    let live_after_base = crate::live_bytes();
    let (quad_blocks, quad_rows) = run_batch(
        mode,
        "batch_4n.lang",
        (BASE_FILES + 1_usize)..=(BASE_FILES + quad_files),
    );
    let live_after_quad = crate::live_bytes();
    assert_eq!(
        (base_rows, quad_rows),
        (BASE_FILES * rows_per_file, quad_files * rows_per_file),
        "{label} rows"
    );
    assert_eq!(
        (base_blocks, quad_blocks),
        (0_u64, 0_u64),
        "{label} allocates zero columns"
    );
    assert_eq!(
        live_after_base, live_before,
        "{label} retained heap must not grow across N={BASE_FILES} files"
    );
    assert_eq!(
        live_after_quad, live_after_base,
        "{label} retained heap must not grow across 4N={quad_files} files"
    );
    assert_eq!(
        base_blocks / u64::try_from(BASE_FILES).expect("N fits u64"),
        quad_blocks / u64::try_from(quad_files).expect("4N fits u64"),
        "{label} per-file allocation constant between N and 4N",
    );
}

ryo_replay::allocation_cases! {
    fn a_second_files_fill_allocates_no_column() {
        measure_fill();
    }
}

/// Measure retained bytes and column allocations across pooled fills.
fn measure_fill() {
    let _profiler = Profiler::builder().testing().build();

    let numbered = crate::numbering::new(
        || PooledFillWalk,
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
        crate::visit_fixture::cells(),
    )
    .expect("pooled fill walk links");
    let (mut reader, mut store) = (numbered.open_typed(), store_table::open_worker(Off));
    let fn_shape = store.prepare(&crate::catalog::new(Relation::Function));
    let link_shape = store.prepare(&crate::catalog::new(Relation::TokenLink));
    let mut symbols = Symbols::empty();
    let source = ByteSlice::from(&b"fn_a fn_b fn_c"[..]);
    let mut consumer = MeasuringConsumer {
        store: &mut store,
        shapes: [&fn_shape, &link_shape],
        mode: MeasureMode::WholeFunction,
        current_file: FileId::from(0_u32),
        fill_blocks: 0_u64,
        verified_rows: 0_usize,
    };

    let mut run_batch = |mode: MeasureMode, path: &'static str, range: RangeInclusive<usize>| {
        consumer.mode = mode;
        consumer.fill_blocks = 0_u64;
        consumer.verified_rows = 0_usize;
        for index in range {
            let file = FileId::from(u32::try_from(index).expect("file id fits u32"));
            let req = WalkRequest {
                path: SourcePath::from(path),
                file,
                source,
                fields: FieldRequest::Unwanted,
                fills: FillDemand::Unwanted,
            };
            consumer.current_file = file;
            crate::visit_fixture::visit(
                &mut reader,
                VisitRequest {
                    request: req,
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut symbols,
                &mut consumer,
            )
            .expect("visit ok");
        }
        (consumer.fill_blocks, consumer.verified_rows)
    };

    for (mode, rows_per_file, label) in [
        (MeasureMode::WholeFunction, 3_usize, "whole Function"),
        (MeasureMode::KeyedTokenLink, 1_usize, "keyed TokenLink"),
    ] {
        assert_pooled_mode_bounds(&mut run_batch, mode, rows_per_file, label);
    }

    // M3: repeated `partial` / `partial_at` calls after the first partial report allocate zero heap blocks.
    let (once_blocks, once_rows) =
        run_batch(MeasureMode::PartialFunction, "partial_once.lang", 100..=100);
    let (many_blocks, many_rows) =
        run_batch(MeasureMode::PartialFunction, "partial_many.lang", 101..=101);
    assert_eq!(
        (once_rows, many_rows),
        (3_usize, 3_usize),
        "partial fills preserve rows"
    );
    assert_eq!(
        once_blocks, many_blocks,
        "repeated partial calls allocate zero extra blocks"
    );
}
