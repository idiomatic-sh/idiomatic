//! Construct the `answer_codec` domain service behind its contract.

use super::interface::AnswerCodecServicePort;
use super::service::AnswerCodecService;
use instrumentation::Instruments;

/// Bind the selected measurement recorder for answer framing and key derivation.
#[must_use = "supply the constructed AnswerCodecServicePort to dependent services"]
pub(crate) fn new<I>(instruments: I) -> impl AnswerCodecServicePort + Clone
where
    I: Instruments,
{
    AnswerCodecService::new(instruments)
}
