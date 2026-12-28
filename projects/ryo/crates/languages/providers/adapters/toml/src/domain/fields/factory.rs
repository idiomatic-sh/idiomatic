//! Factory constructing `FieldsServicePort`.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Construct a reusable `FieldsServicePort`.
pub(crate) fn new<I>(instruments: I) -> impl FieldsServicePort
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
