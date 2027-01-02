//! Construct the `query` entry service.

use super::entry::QueryEntryService;
use crate::public::query::client::Client;
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase;
use ryo_plan::select::interface::SelectServicePort;

/// Construct the `query` client around `operation`, `select`, and `instruments`.
pub(crate) fn new<U, SL, I>(operation: U, select: SL, instruments: I) -> impl Client
where
    U: QueryUseCase + Send + Sync,
    SL: SelectServicePort,
    I: Instruments,
{
    QueryEntryService::new(operation, select, instruments)
}
