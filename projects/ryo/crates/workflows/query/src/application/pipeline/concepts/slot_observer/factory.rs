//! Composition constructor for [`SlotObserverHostServicePort`].

use super::interface::SlotObserverServicePort;
use super::service::SlotObserverService;
use crate::application::pipeline::types::SelectedCorpus;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use instrumentation::Instruments;
use std::sync::Arc;

/// Bind the narrow slot-observer host to shared corpus and answer-codec ports and instruments.
#[must_use = "use the bound slot observer host inside PipelineService"]
pub(crate) fn new<DC, MC, AC, I>(
    corpus: Arc<SelectedCorpus<DC, MC>>,
    answer_codec: Arc<AC>,
    instruments: I,
) -> impl SlotObserverServicePort + Clone
where
    DC: CorpusOutboundPort,
    MC: CorpusOutboundPort,
    AC: AnswerCodecServicePort,
    I: Instruments,
{
    SlotObserverService::new(corpus, answer_codec, instruments)
}
