//! Construct the HTML5 field-name vocabulary service.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Construct a reusable HTML5 `FieldsServicePort`.
pub(crate) const fn new<I>(instruments: I) -> impl FieldsServicePort
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
