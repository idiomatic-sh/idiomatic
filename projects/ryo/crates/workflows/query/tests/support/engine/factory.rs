//! Full cross-file service factory for unit tests (`lib`) and replays (`benches`).
use super::{catalog, cross_file_parts};
use instrumentation::Instruments;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::evaluate;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::types::CrossFileWorkers;
use ryo_engine::missing::interface::MissingServicePort;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_engine::shard_spread::interface::ShardSpreadServicePort;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::sync::Arc;

/// Assembles the unbounded rule-budget service bound to `kit`.
pub(crate) fn budget<I>(kit: I) -> impl RuleBudgetServicePort
where
    I: Instruments,
{
    ryo_engine::rule_budget::factory::new(kit)
}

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
    let cf = cross_file_parts::cross_file_wiring(stores, language, missing, &words, kit.clone());
    let prefix = cf.prefix;
    let worker_kit = kit.clone();
    let evaluate_svc = evaluate::factory::new(
        cf.evaluate_services,
        CompletenessParts {
            runner: move |store| {
                cross_file_parts::runner_with_prefix(store, prefix.clone(), worker_kit.clone())
            },
            operators: cf.operators,
            classifier: cf.classifier,
        },
        cf.locate,
        budget_svc,
        kit.clone(),
        words.clone(),
        cf.trees,
    );
    let workers = CrossFileWorkers {
        stores: cf.stores,
        carry: cf.carry,
        project_collect: cf.project_collect,
        framing: cf.framing,
        evaluate: evaluate_svc,
        last_reader: cf.last_reader,
    };
    ryo_engine::cross_file::factory::new(cf.population, workers, words, spread_svc, kit)
}
