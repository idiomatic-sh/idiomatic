//! Bind screening phases at the scan edge.
use super::interface::ScreeningPassServicePort;
use super::service::ScreeningPassService;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::word_projection::interface::{
    FieldWordsServicePort, FileEntryGrouperServicePort,
};
use crate::screen::interface::ScreenServicePort as Screen;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;

/// Supply all policies before screening a file.
pub fn new<Sc, Sym, Fields, U, G, Kit>(
    screen: Sc,
    symbols: Sym,
    fields: Fields,
    upfront: U,
    grouper: G,
    instruments: Kit,
) -> impl ScreeningPassServicePort<Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Fields: FieldWordsServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    G: FileEntryGrouperServicePort + Send + Sync,
    Kit: Instruments,
{
    ScreeningPassService::new(screen, symbols, fields, upfront, grouper, instruments)
}
