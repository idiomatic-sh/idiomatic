//! Register a typed language pair.
use super::interface::{LanguageConnectionServicePort, WalkEngineServicePort};
use super::service::LanguageConnectionService;
use crate::project::concepts::linked::interface::LinkedServicePort;
use instrumentation::Instruments;

/// Bind the selected engines before the language identity is registered.
pub fn new<W: WalkEngineServicePort, P: LinkedServicePort, I: Instruments>(
    walk: W,
    project: P,
    instruments: I,
) -> impl LanguageConnectionServicePort<Walk = W, Project = P> {
    LanguageConnectionService::new(walk, project, instruments)
}
