//! Construct a profiled arena-indexed lexical scope service.

use super::interface::LexicalScopeServicePort;
use super::service::LexicalScopeService;
use instrumentation::Instruments;
use ryo_relations::table::types::ByteSpan;

/// Create a fresh lexical scope service rooted at `root_span`.
pub fn new(instruments: impl Instruments, root_span: ByteSpan) -> impl LexicalScopeServicePort {
    LexicalScopeService::new(instruments, root_span)
}
