//! Construct the `batch_decode` domain service behind its contract.

use super::interface::BatchDecodeServicePort;
use super::service::BatchDecodeService;
use crate::domain::decode::interface::DecodeServicePort;
use instrumentation::Instruments;

/// Bind the selected answer decoder and measurement recorder for batched slot decoding.
#[must_use = "supply the constructed BatchDecodeServicePort to dependent services"]
pub(crate) fn new<D, I>(decode: D, instruments: I) -> impl BatchDecodeServicePort<Kit = I>
where
    D: DecodeServicePort,
    I: Instruments,
{
    BatchDecodeService::new(decode, instruments)
}
