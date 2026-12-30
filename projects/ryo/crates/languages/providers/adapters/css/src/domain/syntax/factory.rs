//! Construct the CSS grammar vocabulary service.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::Instruments;

/// Construct a reusable CSS `SyntaxServicePort`.
#[must_use = "constructs the CSS syntax vocabulary service"]
pub(crate) const fn new<I, F>(instruments: I, fields: F) -> impl SyntaxServicePort
where
    I: Instruments,
    F: FieldsServicePort,
{
    SyntaxService::new(instruments, fields)
}
