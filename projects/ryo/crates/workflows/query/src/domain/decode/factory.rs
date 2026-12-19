//! Construct the `decode` domain service behind its contract.

use super::interface::DecodeServicePort;
use super::service::DecodeService;
use instrumentation::Instruments;
use ryo_engine::answers::interface::AnswersServicePort;

/// Bind the selected answer-word resolver and measurement recorder for answer decoding.
#[must_use = "supply the constructed DecodeServicePort to dependent services"]
pub(crate) fn new<A, I>(answers: A, instruments: I) -> impl DecodeServicePort
where
    A: AnswersServicePort,
    I: Instruments,
{
    DecodeService::new(answers, instruments)
}
