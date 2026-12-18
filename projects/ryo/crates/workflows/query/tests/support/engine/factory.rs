//! Full cross-file service factory for unit tests (`lib`) and replays (`benches`).
use super::{catalog, cross_file_parts};
use instrumentation::Instruments;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::shard_spread::interface::ShardSpreadServicePort;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::sync::Arc;

/// Assembles the serial cross-file shard-spread service bound to `kit`.
pub(crate) fn serial_spread<S, I>(kit: I) -> impl ShardSpreadServicePort<S> + Clone
where
    S: WorkerTablesServicePort,
    I: Instruments,
{
    ryo_engine::shard_spread::factory::new(kit)
}

/// Assembles the production cross-file evaluation service for tests and replays.
pub(crate) fn cross_file<F, L, M, B, Sp, I>(
    stores: Arc<F>,
    language: Arc<L>,
    missing: M,
    budget_svc: B,
    spread_svc: Sp,
    kit: I,
) -> impl CrossFileServicePort<Store = F::Store, Stores = F, Instruments = I>
where
    F: TablesServicePort + Send + Sync + 'static,
    L: LanguagePortServicePort<Instruments = I> + 'static,
    M: MissingServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Sp: ShardSpreadServicePort<F::Store> + 'static,
    I: Instruments,
{
    let words = catalog::dictionaries(kit.clone());
    let (population_svc, workers) = cross_file_parts::cross_file_parts(
        stores,
        language,
        missing,
        budget_svc,
        &words,
        kit.clone(),
    );
    ryo_engine::cross_file::factory::new(population_svc, workers, words, spread_svc, kit)
}
