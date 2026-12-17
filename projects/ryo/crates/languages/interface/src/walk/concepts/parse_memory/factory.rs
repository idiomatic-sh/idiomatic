//! Bind the worker and heap counter used by one language budget probe.
use super::interface::ParseMemoryServicePort;
use super::service::ParseMemoryService;
use super::types::{HeapBytes, HeapReading};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::connection::types::LanguageConnection;
use crate::project::concepts::linked::interface::LinkedServicePort;
use instrumentation::Instruments;
/// Retain the registered engines and observer through the whole sample.
pub fn new<I, W, P, H>(
    instruments: I,
    linked: &LanguageConnection<W, P>,
    heap: H,
) -> impl ParseMemoryServicePort
where
    I: Instruments,
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    H: FnMut(HeapReading) -> HeapBytes,
{
    ParseMemoryService::new(instruments, linked, heap)
}
