//! Edge composition wiring a `QueryUseCase` workflow and `SelectServicePort` into the `query` client.

use crate::public::query::client::Client;
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;
use ryo_plan::select::interface::SelectServicePort;

/// Wire `operation`, `select`, and `instruments` into the `query` client.
pub(crate) fn build<U, SL, I>(operation: U, select: SL, instruments: I) -> impl Client
where
    U: QueryUseCase + Send + Sync,
    SL: SelectServicePort,
    I: Instruments,
{
    super::factory::new(operation, select, instruments)
}
