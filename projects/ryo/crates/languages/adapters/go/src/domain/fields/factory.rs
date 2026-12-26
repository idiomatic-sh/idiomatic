//! Construct the Go `FieldsServicePort` implementation.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Construct an ordered Go field-name vocabulary service.
pub(crate) fn new<I>(instruments: I) -> impl FieldsServicePort + Clone
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
