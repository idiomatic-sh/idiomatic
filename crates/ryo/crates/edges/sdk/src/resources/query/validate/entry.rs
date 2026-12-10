//! Public `query::validate` and `query::operator_word` entry functions.

use super::composition::{build_for_registrations, build_operator_word};
use crate::domain::language::types::LanguageRegistrations;
use instrumentation::Off as InstrumentsOff;
use ryo_operators::operator_catalog::types::{OperatorName, OperatorWord};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};

/// Validates a RyoQL query against `languages` without running it over a repository.
///
/// # Errors
///
/// Returns [`ValidateError`] when syntax, typing, lowering, or kind checking refuses the query.
pub fn validate(
    languages: &LanguageRegistrations<InstrumentsOff>,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError> {
    let validator = build_for_registrations(languages);
    validator.validate(request)
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or display the returned operator spelling"]
pub fn operator_word(name: OperatorName) -> OperatorWord<'static> {
    build_operator_word(name)
}
