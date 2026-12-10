//! Public `query::validate`, `query::validate_with`, and `query::operator_word` entry functions.

use super::composition::{build_for_registrations, build_operator_word};
use super::schemas::{ValidateRequestSchema, ValidateRequestSchemaError};
use crate::domain::language::types::LanguageRegistrations;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_operators::operator_catalog::types::{OperatorName, OperatorWord};
use ryo_ryoql::syntax::service::root as query_root;
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};

/// Refusal message emitted when a validation request supplies a blank root query document.
const BLANK_QUERY_MESSAGE: &str = "query text is blank";

/// Validates a RyoQL query against `languages` without running it over a repository.
///
/// # Errors
///
/// Returns [`ValidateError`] when syntax, typing, lowering, or kind checking refuses the query.
pub fn validate<K>(
    languages: &LanguageRegistrations<K>,
    request: ValidateRequest,
) -> Result<ValidateReport, ValidateError>
where
    K: Instruments,
{
    validate_with(languages, request, InstrumentsOff)
}

/// Validates a RyoQL query against `languages` while recording instrumentation points on `kit`.
///
/// # Errors
///
/// Returns [`ValidateError`] when syntax, typing, lowering, or kind checking refuses the query.
pub fn validate_with<K, I>(
    languages: &LanguageRegistrations<K>,
    request: ValidateRequest,
    kit: I,
) -> Result<ValidateReport, ValidateError>
where
    K: Instruments,
    I: Instruments,
{
    let root_len = <&str>::from(query_root(&request.text)).len();
    let checked = match ValidateRequest::try_from(ValidateRequestSchema { request }) {
        Ok(valid) => valid,
        Err(ValidateRequestSchemaError::BlankRoot) => {
            return Err(ValidateError::Refused {
                error: RefusedQuery {
                    kind: RefusedKind::Syntax,
                    message: RefusalMessage::from(String::from(BLANK_QUERY_MESSAGE)),
                    span: QuerySpan {
                        start: ByteOffset::from(0_usize),
                        end: ByteOffset::from(root_len),
                    },
                    origin: Attribution::Unlocated,
                },
            });
        }
    };
    let validator = build_for_registrations(languages, kit);
    validator.validate(checked)
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or display the returned operator spelling"]
pub fn operator_word(name: OperatorName) -> OperatorWord<'static> {
    build_operator_word(name)
}
