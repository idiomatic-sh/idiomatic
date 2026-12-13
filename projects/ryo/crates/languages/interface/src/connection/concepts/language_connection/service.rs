//! Constructor and accessors for `LanguageConnection`.

use super::interface::{Connect, Connected, WalkEngine};
use super::types::{LanguageConnection, LinkedEngine, LinkedWalk};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use instrumentation::{Instruments, PointName};
use ryo_relations::LanguageName;
use std::sync::Arc;

impl<I: Instruments> LanguageConnection<I> {
    /// Builds a linked language from its name, build, walk engine, and project engine.
    #[must_use = "discarding the connection drops the linked language"]
    pub fn new<W, P>(name: LanguageName, build: LanguageBuild, walk: W, project: P) -> Self
    where
        W: WalkEngine<Instruments = I> + 'static,
        P: ProjectEngine + 'static,
    {
        Self {
            name,
            build,
            walk: Arc::new(walk),
            project: Arc::new(project),
        }
    }
}

impl<I: Instruments> Connected for LanguageConnection<I> {
    type Instruments = I;

    fn name(&self) -> &LanguageName {
        &self.name
    }
    fn build(&self) -> &LanguageBuild {
        &self.build
    }
    fn walk(&self) -> &LinkedWalk<I> {
        self.walk.as_ref()
    }
    fn project(&self) -> &LinkedEngine {
        self.project.as_ref()
    }
}

/// Builds shared language registrations on the requesting worker.
#[derive(Debug, Clone)]
pub struct LanguageConnectionService<I> {
    /// Kit selected for this language at the composition root.
    instruments: I,
}

impl<I: Instruments> LanguageConnectionService<I> {
    /// Bind the worker independently of the concrete engines being registered.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Connect<I> for LanguageConnectionService<I> {
    type Linked = LanguageConnection<I>;
    fn connect<W, P>(
        &self,
        name: LanguageName,
        build: LanguageBuild,
        walk: W,
        project: P,
    ) -> LanguageConnection<I>
    where
        W: WalkEngine<Instruments = I> + 'static,
        P: ProjectEngine + 'static,
    {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Connection));
        let connection = LanguageConnection::new(name, build, walk, project);
        self.instruments.leave(start, &[]);
        connection
    }
}
