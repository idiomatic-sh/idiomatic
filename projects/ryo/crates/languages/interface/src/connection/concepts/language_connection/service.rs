//! Constructor and accessors for `LanguageConnection`.

use super::interface::WalkEngine;
use super::types::LanguageConnection;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::LanguageName;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::Arc;

impl<Tree: TreeReadServicePort> LanguageConnection<Tree> {
    /// Builds a linked language from its name, build, walk engine, and project engine.
    #[must_use = "discarding the connection drops the linked language"]
    pub fn new<W, P>(name: LanguageName, build: LanguageBuild, walk: W, project: P) -> Self
    where
        W: WalkEngine<Tree = Tree> + 'static,
        P: ProjectEngine + 'static,
    {
        Self {
            name,
            build,
            walk: Arc::new(walk),
            project: Arc::new(project),
        }
    }

    /// Returns the linked language's name.
    #[must_use = "discarding the language name drops the borrowed view"]
    pub const fn name(&self) -> &LanguageName {
        &self.name
    }

    /// Returns the linked language crate's build version.
    #[must_use = "discarding the language build drops the borrowed view"]
    pub const fn build(&self) -> &LanguageBuild {
        &self.build
    }

    /// Returns the language's walk engine; clones share the same instance.
    #[must_use = "discarding the walk engine drops the borrowed engine"]
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
    pub fn walk(&self) -> &dyn WalkEngine<Tree = Tree> {
        self.walk.as_ref()
    }

    /// Returns the language's project engine; clones share the same instance.
    #[must_use = "discarding the project engine drops the borrowed engine"]
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
    pub fn project(&self) -> &dyn ProjectEngine {
        self.project.as_ref()
    }
}

/// Builds shared language registrations on the requesting worker.
pub(crate) struct ConnectionBuilder<I> {
    /// Kit selected for this language at the composition root.
    instruments: I,
}

impl<I: Instruments> ConnectionBuilder<I> {
    /// Bind the worker independently of the concrete engines being registered.
    pub(crate) fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Allocate and erase both supplied engines while preserving the registration identity.
    pub(crate) fn connect<W, P>(
        &self,
        name: LanguageName,
        build: LanguageBuild,
        walk: W,
        project: P,
    ) -> LanguageConnection<W::Tree>
    where
        W: WalkEngine + 'static,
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
