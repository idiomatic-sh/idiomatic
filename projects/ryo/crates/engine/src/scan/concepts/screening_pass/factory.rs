//! Construct the component behind its contract.
use super::interface::{ScreeningPassServicePort, ScreeningViews};
use super::service::ScreeningPassService;
use crate::scan::concepts::{
    file_inputs::service::FactCacheReset,
    upfront_fill::service::UpfrontWords,
    word_projection::service::{FieldWords, FileEntryGrouper},
};
use crate::selection::types::ScreeningPassInputs;
/// Bind the projections and group lifecycle to the caller-selected screening policy.
pub(crate) fn new<Sc, Sym, D, Tab, Lookup, Kit>(
    inputs: ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit>,
) -> impl ScreeningPassServicePort<Kit>
+ ScreeningViews<crate::scan::concepts::file_inputs::service::CatalogWords<D, Tab, Lookup>>
where
    Sc: crate::screen::interface::ScreenServicePort,
    Sym: ryo_language::SymbolTable + Send + Sync,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Kit>,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    Kit: instrumentation::Instruments,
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
