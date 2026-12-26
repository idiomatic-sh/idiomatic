//! Factory constructing the Elixir field-code encoder.

use super::interface::NodeServicePort;
use super::service::NodeService;
use ryo_language::Instruments;

/// Construct an Elixir `Field` -> `FieldCode` encoder.
pub(crate) const fn new<I>(instruments: I) -> impl NodeServicePort + Clone
where
    I: Instruments,
{
    NodeService::new(instruments)
}
