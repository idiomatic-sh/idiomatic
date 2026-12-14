//! Bind the field vocabulary once when the provider opens a worker.

use super::interface::{Fields, OrderedFieldNames};
use ryo_language::Instruments;

/// Use the supplied grammar and the same recorder as the other walk services.
pub(crate) fn new<I, F>(instruments: I, fields: F) -> impl OrderedFieldNames
where
    I: Instruments,
    F: Fields,
{
    super::service::OrderedFields::new(instruments, fields)
}
