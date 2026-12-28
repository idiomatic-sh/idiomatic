//! Construct the SQL field-name vocabulary service.

use super::interface::FieldsServicePort;
use super::service::FieldsService;
use ryo_language::Instruments;

/// Construct a reusable `FieldsServicePort` bound to `instruments`.
#[must_use = "constructs the SQL field-name vocabulary service"]
pub(crate) const fn new<I>(instruments: I) -> impl FieldsServicePort
where
    I: Instruments,
{
    FieldsService::new(instruments)
}
