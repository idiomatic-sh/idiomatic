//! Construct the private command runner with the collaborators selected at startup.
use super::CliRunnerServicePort;
use super::query::QueryDispatchServicePort;
use super::service::CliRunnerService;
use instrumentation::Instruments;
use ryo_language::author::types::RootPath;

/// Bind the startup environment and query dispatcher to the runner.
pub(crate) fn new<I, D>(kit: I, here: RootPath, dispatch: D) -> impl CliRunnerServicePort
where
    I: Instruments,
    D: QueryDispatchServicePort,
{
    CliRunnerService::new(kit, here, dispatch)
}
