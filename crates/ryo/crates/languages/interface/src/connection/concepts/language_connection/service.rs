//! Constructor and accessors for `LanguageConnection`.

use super::interface::WalkEngine;
use super::types::{LanguageConnection, LanguageConnectionState};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use ryo_relations::LanguageName;
use std::sync::Arc;

impl LanguageConnection {
    /// Builds a linked language from its name, build, walk engine, and project engine.
    #[must_use = "discarding the connection drops the linked language"]
    pub fn new<W, P>(name: LanguageName, build: LanguageBuild, walk: W, project: P) -> Self
    where
        W: WalkEngine + 'static,
        P: ProjectEngine + 'static,
    {
        Self::from(LanguageConnectionState {
            name,
            build,
            walk: Arc::new(walk),
            project: Arc::new(project),
        })
    }

    /// Returns the linked language's name.
    #[must_use = "discarding the language name drops the borrowed view"]
    pub fn name(&self) -> &LanguageName {
        let state: &LanguageConnectionState = self.as_ref();
        &state.name
    }

    /// Returns the linked language crate's build version.
    #[must_use = "discarding the language build drops the borrowed view"]
    pub fn build(&self) -> &LanguageBuild {
        let state: &LanguageConnectionState = self.as_ref();
        &state.build
    }

    /// Returns the language's walk engine; clones share the same instance.
    #[must_use = "discarding the walk engine drops the borrowed engine"]
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    pub fn walk(&self) -> &dyn WalkEngine {
        let state: &LanguageConnectionState = self.as_ref();
        state.walk.as_ref()
    }

    /// Returns the language's project engine; clones share the same instance.
    #[must_use = "discarding the project engine drops the borrowed engine"]
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    pub fn project(&self) -> &dyn ProjectEngine {
        let state: &LanguageConnectionState = self.as_ref();
        state.project.as_ref()
    }
}
