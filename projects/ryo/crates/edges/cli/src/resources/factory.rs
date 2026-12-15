//! Construct the private command runner with the collaborators selected at startup.
use super::CliRunnerServicePort;
use super::query::QueryCommand;
use super::service::CliRunnerService;
use crate::edge::Edge;
use crate::languages::Registered;
use crate::outcome::Outcome;
use crate::output::progress::ProgressSlot;
use crate::output::render::interface::Render;
use crate::output::render::types::{Destination, Format};
use instrumentation::Instruments;
use ryo_language::{Dictionaries, FixedNamesError, RootPath};
use ryo_query::WorkerCount;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the startup environment and both deferred selections to the runner.
pub(crate) fn new<I, Connect, Present, Dispatch, Words, Trees, R>(
    kit: I,
    here: RootPath,
    machine: WorkerCount,
    connect: Connect,
    present: Present,
    dispatch_query: Dispatch,
) -> impl CliRunnerServicePort
where
    I: Instruments,
    Connect: Fn() -> Result<Registered<I, Words, Trees>, FixedNamesError>,
    Words: Dictionaries<Instruments = I>,
    Trees: TreesServicePort,
    Present: Fn(Format, ProgressSlot, Destination, I) -> R,
    R: Render,
    Dispatch: Fn(Edge<I, R, Words, Trees>, QueryCommand) -> Outcome,
{
    CliRunnerService::new(kit, here, machine, connect, present, dispatch_query)
}
