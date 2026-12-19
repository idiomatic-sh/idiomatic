//! Composition of file relation validation, translation and host materialization.
use super::interface::FileRelationsServicePort;
use super::service::FileRelationsService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
/// Bind the worker vocabulary and mapping policy once.
pub fn new<D, Tab, I>(
    dictionaries: D,
    table: Tab,
    instruments: I,
) -> impl FileRelationsServicePort<Dictionaries = D> + Clone
where
    D: InternServicePort,
    Tab: TableServicePort,
    I: Instruments,
{
    FileRelationsService::new(dictionaries, table, instruments)
}
