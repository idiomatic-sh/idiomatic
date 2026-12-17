//! Constructor and accessors for `LanguageConnection`.

use super::interface::{LanguageConnectionServicePort, WalkEngineServicePort};
use super::types::{LanguageConnection, LanguageIdentity};
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort as ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::LanguageName;
use std::sync::Arc;

/// Builds shared language registrations on the requesting worker.
pub(super) struct LanguageConnectionService<W, P, I> {
    walk: W,
    project: P,
    instruments: I,
}

impl<W: WalkEngineServicePort, P: ProjectEngine, I: Instruments>
    LanguageConnectionService<W, P, I>
{
    pub(super) fn new(walk: W, project: P, instruments: I) -> Self {
        Self {
            walk,
            project,
            instruments,
        }
    }
}

impl<W: WalkEngineServicePort, P: ProjectEngine, I: Instruments> LanguageConnectionServicePort
    for LanguageConnectionService<W, P, I>
{
    type Walk = W;
    type Project = P;

    fn connect(self, name: LanguageName, build: LanguageBuild) -> LanguageConnection<W, P> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Connection));
        let connection = LanguageConnection {
            identity: LanguageIdentity { name, build },
            walk: Arc::new(self.walk),
            project: Arc::new(self.project),
        };
        self.instruments.leave(start, &[]);
        connection
    }
}
