//! Construct the `ESTree` field vocabulary service.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Bind the worker's measuring kit to the `ESTree` field vocabulary service.
pub(crate) fn new<I>(instruments: I) -> impl FieldsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
