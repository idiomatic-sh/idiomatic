//! Factory constructing `SyntaxServicePort`.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::Instruments;

/// Construct a reusable Markdown `SyntaxServicePort`.
pub(crate) fn new<I, F>(instruments: I, fields: F) -> impl SyntaxServicePort
where
    I: Instruments,
    F: FieldsServicePort,
{
    SyntaxService::new(instruments, fields)
}
