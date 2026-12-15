//! Construct the component behind its contract.
use super::interface::FileLendServicePort;
use super::service::FileLendService;
use crate::scan::concepts::evaluation::interface::EvaluationServicePort;
use instrumentation::Instruments;
use ryo_language::SymbolTable;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain the caller-selected evaluator and symbols for all file visits.
pub(crate) fn new<S, Eval, Sym, I>(
    eval: Eval,
    symbols: Sym,
    instruments: I,
) -> impl FileLendServicePort<S, I>
where
    Eval: EvaluationServicePort<S, I>,
    Sym: SymbolTable + Send + Sync,
    S: Tables,
    I: Instruments,
{
    FileLendService::new(eval, symbols, instruments)
}
