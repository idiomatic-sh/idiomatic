//! Bind one validator to the caller's checker, judge, language resolver and recorder.
use super::interface::ValidateUseCase;
use super::use_case::ValidateUseCaseImpl;
use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::outbound::check::interface::CheckOutboundPort;
use crate::outbound::judge::interface::JudgeOutboundPort;
use core::fmt::Debug;
use instrumentation::Instruments;

/// Bind the direct collaborators of this use case.
#[must_use = "validate requests with the bound workflow"]
pub(crate) const fn new<I>(
    check: impl CheckOutboundPort,
    judge: impl JudgeOutboundPort,
    language: impl ValidationLanguagesServicePort<Instruments = I>,
    instruments: I,
) -> impl ValidateUseCase + Debug
where
    I: Instruments,
{
    ValidateUseCaseImpl::new(check, judge, language, instruments)
}
