//! Crate-visible factory constructing `StreamSinkService` behind `StreamSinkServicePort`.

use super::errors::StreamSinkError;
use super::interface::StreamSinkServicePort;
use super::service::StreamSinkService;
use super::types::StreamFileIndex;
use crate::outbound::cache::interface::CacheOutboundPort;
use instrumentation::Instruments;
use ryo_operators::direct_match::schema::DirectHit;

/// Construct a [`StreamSinkServicePort`] forwarding mid-file chunks to `cache` and `on_chunk`.
pub(crate) fn new<C, F, I>(cache: C, on_chunk: F, instruments: I) -> impl StreamSinkServicePort
where
    C: CacheOutboundPort,
    F: Fn(StreamFileIndex, &[DirectHit]) -> Result<(), StreamSinkError> + Send,
    I: Instruments + Send + Sync,
{
    StreamSinkService::new(cache, on_chunk, instruments)
}
