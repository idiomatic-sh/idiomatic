//! Compose the reader and evaluator for one worker.
use super::interface::FileLendServicePort;
use super::service::FileLendService;
use crate::scan::concepts::evaluation::interface::EvaluationServicePort;
use crate::scan::concepts::fact_access::interface::FactAccessServicePort;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Retain the selected evaluation, fact, and symbol policies across file visits.
pub fn new<S, E, A, Sym, I>(
    eval: E,
    access: A,
    symbols: Sym,
    instruments: I,
) -> impl FileLendServicePort<S, I>
where
    S: Tables,
    I: Instruments,
    E: EvaluationServicePort<S, I> + Send + Sync,
    A: FactAccessServicePort<Instruments = I> + Send + Sync,
    Sym: SymbolTableServicePort + Send + Sync,
{
    FileLendService::new(eval, access, symbols, instruments)
}
