//! Factory constructing a profiled [`LexicalScopeServicePort`].

use super::interface::LexicalScopeServicePort;
use super::service::LexicalScopeService;
use instrumentation::Instruments;

/// Construct a reusable arena-backed lexical scope service binding `instruments`.
#[must_use = "use the lexical scope service to open per-file scope sessions"]
pub fn new<I: Instruments>(instruments: I) -> impl LexicalScopeServicePort {
    LexicalScopeService::new(instruments)
}
