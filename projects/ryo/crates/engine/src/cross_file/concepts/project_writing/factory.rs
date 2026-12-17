//! Write validated project rows into worker tables and per-file slices.
use super::interface::ProjectWritingServicePort;
use super::service::ProjectWritingService;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use std::ops::Deref;
/// Supply schema, symbol reader, dictionaries and measurements.
pub fn new<C, Y, D, I, Cat, Sym>(
    catalog: C,
    symbols: Y,
    dictionaries: D,
    instruments: I,
) -> impl ProjectWritingServicePort<Kit = I>
where
    C: Deref<Target = Cat> + Clone + Send + Sync,
    Y: Deref<Target = Sym> + Clone + Send + Sync,
    Cat: Catalog,
    Sym: SymbolTable,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    ProjectWritingService::new(catalog, symbols, dictionaries, instruments)
}
