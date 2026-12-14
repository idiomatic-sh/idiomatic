//! Bind one validator to the caller's checker, judge, language resolver and recorder.

use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::inbound::use_cases::validate::{self, interface::ValidateUseCase};
use crate::outbound::check::interface::CheckOutboundPort;
use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;

/// Construct a validator once and reuse it across requests.
///
/// The implementation and its constructor are private.
///
/// ```compile_fail,E0603
/// use ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl;
/// ```
#[must_use = "validate requests with the bound workflow"]
pub const fn new<I>(
    check: impl CheckOutboundPort,
    judge: impl JudgeOutboundPort,
    language: impl ValidationLanguagesServicePort<Instruments = I>,
    instruments: I,
) -> impl ValidateUseCase + core::fmt::Debug
where
    I: Instruments,
{
    validate::factory::new(check, judge, language, instruments)
}
