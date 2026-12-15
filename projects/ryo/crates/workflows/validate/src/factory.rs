//! Bind caller-selected inputs for one validation component.

use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::inbound::use_cases::validate::{self, interface::ValidateUseCase};
use crate::outbound::check::interface::CheckOutboundPort;
use crate::outbound::judge::interface::JudgeOutboundPort;
use instrumentation::Instruments;
use ryo_language::LanguagePort;
use ryo_plan::lower::interface::Lower;
use ryo_ryoql::Check;

/// Bind dependencies once, then select the validation component to construct.
///
/// The implementation and its constructor are private.
///
/// ```compile_fail,E0603
/// use ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl;
/// ```
#[must_use = "construct a validation component from the selected inputs"]
pub const fn new<T>(inputs: T) -> impl ValidationFactory<T> {
    Bound(inputs)
}

/// Construct the component selected by the caller from its bound inputs.
pub trait ValidationFactory<Inputs> {
    /// Adapt a RyoQL checker for validation.
    #[must_use = "supply the checker to validation"]
    fn check<C, I>(self) -> impl CheckOutboundPort
    where
        Inputs: Into<(C, I)>,
        C: Check,
        I: Instruments;

    /// Adapt the selected plan lowering service for validation.
    #[must_use = "supply the judge to validation"]
    fn judge<L, I>(self) -> impl JudgeOutboundPort
    where
        Inputs: Into<(L, I)>,
        L: Lower,
        I: Instruments;

    /// Resolve linked vocabularies and declarations.
    #[must_use = "supply the language resolver to validation"]
    fn languages<L, I>(self) -> impl ValidationLanguagesServicePort<Instruments = I>
    where
        Inputs: Into<(L, I)>,
        L: LanguagePort<Instruments = I>,
        I: Instruments;

    /// Bind the validator to its three independently selected collaborators.
    #[must_use = "run the constructed validator"]
    fn validate<C, J, L, I>(self) -> impl ValidateUseCase + core::fmt::Debug
    where
        Inputs: Into<(C, J, L, I)>,
        C: CheckOutboundPort,
        J: JudgeOutboundPort,
        L: ValidationLanguagesServicePort<Instruments = I>,
        I: Instruments;
}

/// Dependencies selected by the composition root.
struct Bound<T>(T);

impl<Inputs> ValidationFactory<Inputs> for Bound<Inputs> {
    fn check<C, I>(self) -> impl CheckOutboundPort
    where
        Inputs: Into<(C, I)>,
        C: Check,
        I: Instruments,
    {
        let (check, kit) = self.0.into();
        crate::outbound::check::adapters::ryoql::factory::new(check, kit)
    }

    fn judge<L, I>(self) -> impl JudgeOutboundPort
    where
        Inputs: Into<(L, I)>,
        L: Lower,
        I: Instruments,
    {
        let (lower, kit) = self.0.into();
        crate::outbound::judge::adapters::plan::factory::new(lower, kit)
    }

    fn languages<L, I>(self) -> impl ValidationLanguagesServicePort<Instruments = I>
    where
        Inputs: Into<(L, I)>,
        L: LanguagePort<Instruments = I>,
        I: Instruments,
    {
        let (language, kit) = self.0.into();
        crate::domain::validation_languages::factory::new(language, kit)
    }

    fn validate<C, J, L, I>(self) -> impl ValidateUseCase + core::fmt::Debug
    where
        Inputs: Into<(C, J, L, I)>,
        C: CheckOutboundPort,
        J: JudgeOutboundPort,
        L: ValidationLanguagesServicePort<Instruments = I>,
        I: Instruments,
    {
        let (check, judge, languages, kit) = self.0.into();
        validate::factory::new(check, judge, languages, kit)
    }
}
