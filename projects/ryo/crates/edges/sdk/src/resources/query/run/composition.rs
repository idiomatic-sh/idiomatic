//! Edge composition for `query run`.

use super::interface::RunEntryServicePort;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;

/// Wire a caller-selected query workflow into the `query run` SDK entry.
pub(crate) const fn build(operation: impl QueryUseCase) -> impl RunEntryServicePort {
    super::factory::new(operation)
}
