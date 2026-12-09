//! Constructor and accessors for `LanguageConnection`.

use super::interface::WalkEngine;
use super::types::{LanguageConnection, construct, get_build, get_name, get_project, get_walk};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use ryo_relations::LanguageName;

impl LanguageConnection {
    /// Builds a linked language from its name, build, walk engine, and project engine.
    #[must_use = "discarding the connection drops the linked language"]
    pub fn new<W, P>(name: LanguageName, build: LanguageBuild, walk: W, project: P) -> Self
    where
        W: WalkEngine + 'static,
        P: ProjectEngine + 'static,
    {
        construct(name, build, walk, project)
    }

    /// Returns the linked language's name.
    #[must_use = "discarding the language name drops the borrowed view"]
    pub const fn name(&self) -> &LanguageName {
        get_name(self)
    }

    /// Returns the linked language crate's build version.
    #[must_use = "discarding the language build drops the borrowed view"]
    pub const fn build(&self) -> &LanguageBuild {
        get_build(self)
    }

    /// Returns the language's walk engine; clones share the same instance.
    #[must_use = "discarding the walk engine drops the borrowed engine"]
    pub fn walk(&self) -> &dyn WalkEngine {
        get_walk(self)
    }

    /// Returns the language's project engine; clones share the same instance.
    #[must_use = "discarding the project engine drops the borrowed engine"]
    pub fn project(&self) -> &dyn ProjectEngine {
        get_project(self)
    }
}
