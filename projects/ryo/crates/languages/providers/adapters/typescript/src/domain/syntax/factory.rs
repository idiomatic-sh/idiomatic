//! Construct the TypeScript grammar vocabulary service.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::Instruments;

/// Bind vocabulary measurement and ordered field names once at provider construction.
pub(crate) fn new<I, F>(
    instruments: I,
    fields: F,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    F: FieldsServicePort + Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, fields)
}
