//! Construct the `key_inputs` domain service behind its contract.

use super::interface::KeyInputsServicePort;
use super::service::KeyInputsService;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use instrumentation::Instruments;

/// Bind the selected answer codec and measurement recorder for key-input hashing.
#[must_use = "supply the constructed KeyInputsServicePort to dependent services"]
pub(crate) fn new<C, I>(codec: C, instruments: I) -> impl KeyInputsServicePort + Clone
where
    C: AnswerCodecServicePort + Clone,
    I: Instruments,
{
    KeyInputsService::new(codec, instruments)
}
