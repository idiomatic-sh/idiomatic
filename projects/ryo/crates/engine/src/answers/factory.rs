//! Wire the answer publisher.
use super::interface::AnswersServicePort;
use super::service::AnswersService;
use instrumentation::Instruments;

/// Use the edge's recorder for every publication session.
pub fn new(instruments: impl Instruments) -> impl AnswersServicePort {
    AnswersService::new(instruments)
}
