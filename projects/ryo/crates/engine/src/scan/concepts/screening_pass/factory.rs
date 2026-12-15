//! Construct the component behind its contract.
use super::interface::{ScreeningPassServicePort, ScreeningViews};
use super::service::ScreeningPassService;
use crate::scan::concepts::file_inputs::service::{CatalogWords, FactCacheReset};
use crate::scan::concepts::upfront_fill::service::UpfrontWords;
use crate::scan::concepts::word_projection::service::{FieldWords, FileEntryGrouper};
use crate::screen::interface::ScreenServicePort;
use crate::selection::types::ScreeningPassInputs;
use instrumentation::Instruments;
use ryo_language::SymbolTable;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Bind the projections and group lifecycle to the caller-selected screening policy.
pub(crate) fn new<Sc, Sym, D, Tab, Lookup, Kit>(
    inputs: ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit>,
) -> impl ScreeningPassServicePort<Kit> + ScreeningViews<CatalogWords<D, Tab, Lookup>>
where
    Sc: ScreenServicePort,
    Sym: SymbolTable + Send + Sync,
    D: InternServicePort<Instruments = Kit>,
    Tab: TableServicePort,
    Lookup: TreeLookupServicePort,
    Kit: Instruments,
{
    let ScreeningPassInputs {
        screen,
        symbols,
        dictionaries,
        table,
        lookup,
        instruments,
    } = inputs;
    ScreeningPassService::new(
        screen,
        symbols,
        FieldWords::new(dictionaries.clone()),
        UpfrontWords::new(dictionaries, table, lookup),
        FactCacheReset::new(instruments.clone()),
        FileEntryGrouper::new(instruments.clone()),
        instruments,
    )
}
