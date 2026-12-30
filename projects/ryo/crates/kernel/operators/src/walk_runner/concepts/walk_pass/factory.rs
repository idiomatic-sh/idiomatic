//! Factory for `WalkPassServicePort`.

use super::interface::WalkPassServicePort;
use super::service::WalkPassService;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use instrumentation::Instruments;

/// Construct a `WalkPassServicePort` from injected screening and token-root ports.
#[must_use = "use the walk pass service inside the walk runner"]
pub fn new<Sc, Tr, I>(screener: Sc, token_roots: Tr, instruments: I) -> impl WalkPassServicePort
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    WalkPassService::new(screener, token_roots, instruments)
}
