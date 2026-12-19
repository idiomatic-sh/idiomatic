//! Bind screening phases at the scan edge.
use super::interface::ScreeningPassServicePort;
use super::service::ScreeningPassService;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::word_projection::interface::WordProjectionServicePort;
use crate::screen::interface::ScreenServicePort as Screen;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;

/// Supply all policies before screening a file.
pub fn new<Sc, Sym, Proj, U, Kit>(
    screen: Sc,
    symbols: Sym,
    projection: Proj,
    upfront: U,
    instruments: Kit,
) -> impl ScreeningPassServicePort<Kit>
where
    Sc: Screen,
    Sym: SymbolTable + Send + Sync,
    Proj: WordProjectionServicePort + Send + Sync,
    U: UpfrontFillServicePort<Instruments = Kit> + Send + Sync,
    Kit: Instruments,
{
    ScreeningPassService::new(screen, symbols, projection, upfront, instruments)
}
