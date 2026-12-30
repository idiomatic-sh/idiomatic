//! Construct the Go `SyntaxServicePort` implementation.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::Instruments;

/// Construct a Go syntax vocabulary service backed by `fields`.
pub(crate) fn new<I, F>(instruments: I, fields: F) -> impl SyntaxServicePort + Clone
where
    I: Instruments,
    F: FieldsServicePort + Clone,
{
    SyntaxService::new(instruments, fields)
}
