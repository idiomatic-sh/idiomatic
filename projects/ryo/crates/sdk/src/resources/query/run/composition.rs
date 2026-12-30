//! Edge composition wiring a `QueryUseCase` workflow into the `query run` SDK entry.

use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;

/// Wire `operation` and `instruments` into the `query run` SDK entry.
pub(crate) const fn build<U, I>(
    operation: U,
    instruments: I,
) -> impl RunEntryServicePort<Loader = U::Loader, Sink = U::Sink>
where
    U: QueryUseCase,
    U::Loader: FileLoaderServicePort,
    U::Sink: QuerySinkServicePort,
    I: Instruments,
{
    super::factory::new(operation, instruments)
}
