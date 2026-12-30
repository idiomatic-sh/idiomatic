//! Construct the `query run` SDK entry service.

use super::entry::RunEntryService;
use super::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;

/// Construct the `query run` SDK entry service around `operation` and `instruments`.
pub(crate) const fn new<U, I>(
    operation: U,
    instruments: I,
) -> impl RunEntryServicePort<Loader = U::Loader, Sink = U::Sink>
where
    U: QueryUseCase,
    U::Loader: FileLoaderServicePort,
    U::Sink: QuerySinkServicePort,
    I: Instruments,
{
    RunEntryService::new(operation, instruments)
}
