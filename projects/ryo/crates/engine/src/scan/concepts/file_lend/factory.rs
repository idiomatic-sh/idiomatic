//! Construct the component behind its contract.
use super::{interface::FileLendServicePort, service::FileLendService};
use crate::scan::concepts::{
    rule_eval::interface::NodeFactoryServicePort,
    screening_pass::interface::ScreeningPassServicePort,
};
use instrumentation::Instruments;
use ryo_language::SymbolTable;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Retain the caller-selected screening pass, operator evaluator and symbols.
pub(crate) fn new<S, Pass, Nodes, Sym, I, D, Tab, Lookup>(
    pass: Pass,
    nodes: Nodes,
    symbols: Sym,
    dictionaries: D,
    table: Tab,
    lookup: Lookup,
    instruments: I,
) -> impl FileLendServicePort<S, I>
where
    Pass: ScreeningPassServicePort<I>,
    Nodes: NodeFactoryServicePort<S, I> + Send + Sync,
    Sym: SymbolTable + Send + Sync,
    S: Tables,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    let eval = crate::scan::concepts::evaluation::service::EvaluationService::new(
        pass,
        nodes,
        dictionaries,
        table,
        lookup,
        instruments.clone(),
    );
    FileLendService::new(eval, symbols, instruments)
}
