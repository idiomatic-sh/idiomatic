//! Register a typed language pair.
use super::interface::ConnectionServicePort;
use super::service::ConnectionService;
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::project::concepts::linked::interface::LinkedServicePort;
use instrumentation::Instruments;

/// Bind the selected engines before the language identity is registered.
pub fn new<W, P, I>(
    walk: W,
    project: P,
    instruments: I,
) -> impl ConnectionServicePort<Walk = W, Project = P>
where
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    I: Instruments,
{
    ConnectionService::new(walk, project, instruments)
}
