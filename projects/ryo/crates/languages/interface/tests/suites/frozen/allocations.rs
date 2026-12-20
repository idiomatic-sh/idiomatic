//! DHAT allocation comparison proving `NumberedWalk` reading allocates no more blocks than its parser library (`tests.tsv:50`).
use crate::author_fixture;
use crate::language_fixture::AllocatingLanguage;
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
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort as _;
use crate::visit_fixture::Bound;
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_operators::prepare::types::Demand;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::FileSummary;
use ryo_tree::tree_read::types::SyntaxAcceptance;
use ryo_tree::trees::interface::TreesServicePort as _;

/// Number of paired warm-up iterations before measuring.
const WARMUPS: usize = 3;
/// Number of measured iterations for both reading and parser-only baseline.
const ITERATIONS: usize = 20;
/// Sample source parsed on every iteration.
const SAMPLE: &[u8] = b"fn one() {}\nfn two() {}\n";
/// Consumer filling `Relation::Function` through the full production `write_filled -> fill -> filled -> bound -> read -> release` lifecycle.
struct PooledFunctionConsumer<'s, T>
where
    T: Tables,
{
    /// Worker store lending pooled column buffers.
    store: &'s mut T,
    /// Prepared 4-column shape of `Relation::Function`.
    shape: &'s T::Prepared,
    /// Number of rows filled on the most recent file.
    last_rows: usize,
    /// Whether the most recent tree recorded `SyntaxAcceptance::Accepted`.
    last_accepted: bool,
    /// Number of diagnostics on the most recent tree.
    last_diagnostics: usize,
}

impl<T> NumberedConsumer for PooledFunctionConsumer<'_, T>
where
    T: Tables,
{
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<T: Tables, F: FactSource> ConsumeServicePort for Bound<'_, PooledFunctionConsumer<'_, T>, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Bound(receiver, facts) = self;
        receiver.last_accepted =
            FileSummary::from(file.tree).acceptance == SyntaxAcceptance::Accepted;
        receiver.last_diagnostics = usize::from(FileSummary::from(file.tree).errors);
        let mut writer = receiver.store.write_filled(receiver.shape);
        let ans = F::Fill::from((&mut *facts, &mut writer)).fill(
            Relation::Function,
            &Demand::Exists,
            file.fact_words,
        );
        assert_eq!(
            ans,
            FactAnswer::Answered(FillExtent::Asked),
            "function fills"
        );
        let slot = writer.filled().expect("validated fill");
        let table = receiver.store.bound(&slot);
        let reader = receiver.store.read(&table);
        let rows = usize::from(reader.rows());
        assert_eq!(rows, 2_usize, "two function tokens written");
        let _first = reader.column(0_u32.into()).at(RowNumber::from(0_u32));
        receiver.last_rows = rows;
        drop(slot);
        receiver.store.release(table);
    }
}

/// Runs `step` `count` times, returning total DHAT heap blocks allocated or `None` on failure.
fn measure_blocks(count: usize, mut step: impl FnMut() -> bool) -> Option<u64> {
    let before = crate::blocks();
    for _ in 0..count {
        if !step() {
            return None;
        }
    }
    Some(crate::blocks() - before)
}

/// Runs the parser-only baseline over `source` into `tree`.
fn run_baseline(tree: &mut impl TreeRead, source: ByteSlice<'_>) -> bool {
    let writer = tree.writer(AllocatingLanguage::KIND_COUNT);
    crate::language_fixture::library_parse(source, writer);
    let finished = writer.finished();
    let accepted = finished.acceptance_of();
    assert_eq!(accepted, SyntaxAcceptance::Accepted, "baseline acceptance");
    true
}

/// Runs the allocation row over `language` and returns whether reading allocates no more blocks than the library parse.
fn held(language: AllocatingLanguage) -> bool {
    let Ok(numbered) = crate::numbering::new(
        move || language,
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
        crate::visit_fixture::cells(),
    ) else {
        return false;
    };
    let mut reader = numbered.open_typed();
    let mut store = store_table::open_worker(Off);
    let prepared = store.prepare(&crate::catalog::new(Relation::Function));
    let (mut baseline_tree, mut symbols) =
        (crate::fixture_trees::new(Off).empty(), Symbols::default());
    let request = WalkRequest {
        path: SourcePath::from("sample.double"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(SAMPLE),
        fields: FieldRequest::Unwanted,
        fills: FillDemand::Unwanted,
    };
    let mut consumer = PooledFunctionConsumer {
        store: &mut store,
        shape: &prepared,
        last_rows: 0_usize,
        last_accepted: false,
        last_diagnostics: 0_usize,
    };

    let visit = VisitRequest {
        request,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let warmed = measure_blocks(WARMUPS, || {
        let ok =
            crate::visit_fixture::visit(&mut reader, visit, &mut symbols, &mut consumer).is_ok();
        ok && run_baseline(&mut baseline_tree, request.source)
    });
    if warmed.is_none() {
        return false;
    }
    assert_eq!(consumer.last_rows, 2_usize, "two function tokens written");
    assert!(consumer.last_accepted, "syntax acceptance recorded");
    assert_eq!(consumer.last_diagnostics, 1_usize, "metadata diagnostic");

    let live_before = crate::live_bytes();
    let Some(reading_blocks) = measure_blocks(ITERATIONS, || {
        crate::visit_fixture::visit(&mut reader, visit, &mut symbols, &mut consumer).is_ok()
    }) else {
        return false;
    };
    let live_after = crate::live_bytes();
    assert_eq!(
        live_after, live_before,
        "warmed language reading must not retain heap across iterations"
    );
    let Some(parser_blocks) = measure_blocks(ITERATIONS, || {
        run_baseline(&mut baseline_tree, request.source)
    }) else {
        return false;
    };
    reading_blocks <= parser_blocks
}

ryo_replay::allocation_cases! {
    fn reading_allocates_as_the_parser_library_does() {
        measure_language();
    }
}

/// Check both the baseline reader and a deliberately allocating reader.
fn measure_language() {
    let baseline = Profiler::builder().testing().build();
    let library_only = held(AllocatingLanguage {
        greedy_reader: false,
    });
    drop(baseline);

    let control = Profiler::builder().testing().build();
    let extra_allocation = held(AllocatingLanguage {
        greedy_reader: true,
    });
    drop(control);

    assert!(
        library_only && !extra_allocation,
        "expected library-only reads to meet the budget ({library_only}) and a reader allocating per element to exceed it ({extra_allocation})"
    );
}
