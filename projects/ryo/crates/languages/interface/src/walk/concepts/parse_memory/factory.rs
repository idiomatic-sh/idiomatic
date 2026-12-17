//! Bind the worker and heap counter used by one language budget probe.
use super::interface::ParseMemoryServicePort;
use super::service::ParseMemoryService;
use super::types::HeapBytes;
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::project::concepts::linked::interface::LinkedServicePort;
use instrumentation::Instruments;
/// Retain the registered engines and observer through the whole sample.
pub fn new<
    I: Instruments,
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    H: FnMut() -> HeapBytes,
>(
    instruments: I,
    linked: &LanguageConnection<W, P>,
    heap: H,
) -> impl ParseMemoryServicePort {
    ParseMemoryService::new(instruments, linked, heap)
}
