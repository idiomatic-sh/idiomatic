//! Public [`Validator`] entry methods and `query::operator_word` lookup.

use super::super::InstrumentsOff;
use super::super::types::LanguageRegistrations;
use super::composition::{build_operator_word, build_silent_validator, build_validator};
use super::interface::ValidateEntryServicePort;
use super::schemas::read as read_validate_request;
use super::types::{ValidationPoint, Validator};
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::{OperatorName, OperatorWord};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};

impl Validator<()> {
    /// Builds and wires a validator once over `languages` with silent instrumentation.
    ///
    /// Functions borrowing this handle can accept `&Validator<impl ValidateEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn new(
        languages: LanguageRegistrations<InstrumentsOff>,
    ) -> Validator<impl ValidateEntryServicePort> {
        build_silent_validator(languages)
    }

    /// Builds and wires a validator once over `languages` while recording instrumentation points
    /// on the registration bundle's kit.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn instrumented<I>(
        languages: LanguageRegistrations<I>,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        I: Instruments,
    {
        build_validator(languages)
    }
}

impl<U: ValidateEntryServicePort> Validator<U> {
    /// Validates a RyoQL query against the registered languages without running it over a
    /// repository.
    ///
    /// # Errors
    ///
    /// Returns [`ValidateError`] when syntax, typing, lowering, or kind checking refuses the
    /// query.
    pub fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let checked = read_validate_request(request)?;
        self.inner.validate(checked)
    }
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or display the returned operator spelling"]
pub fn operator_word(name: OperatorName) -> OperatorWord<'static> {
    build_operator_word(name)
}

/// Bind one workflow to the SDK recorder for every dispatch.
pub(super) struct ValidateEntryService<V, I> {
    /// Composed validator selected by the caller.
    workflow: V,
    /// Measurement kit supplied at construction.
    instruments: I,
}

impl<V: ValidateUseCase, I: Instruments> ValidateEntryService<V, I> {
    /// Keep both collaborators for the lifetime of this entry.
    pub(super) const fn new(workflow: V, instruments: I) -> Self {
        Self {
            workflow,
            instruments,
        }
    }
}

impl<V: ValidateUseCase, I: Instruments> ValidateEntryServicePort for ValidateEntryService<V, I> {
    fn validate(&self, request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        self.instruments
            .measure(ValidationPoint::Dispatch.into(), || {
                self.workflow.validate(request)
            })
    }
}
