//! Construct the CSS field-name vocabulary service.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Construct a reusable CSS `FieldsServicePort`.
#[must_use = "constructs the CSS field vocabulary service"]
pub(crate) const fn new<I>(instruments: I) -> impl FieldsServicePort
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
