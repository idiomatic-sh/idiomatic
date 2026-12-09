//! Storage representation of a linked `LanguageConnection`.

use super::interface::WalkEngine;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use core::fmt;
use ryo_relations::LanguageName;
use std::sync::Arc;

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection {
    /// Logical language name.
    name: LanguageName,
    /// Package build version of the linked language crate.
    build: LanguageBuild,
    /// Erased per-file walk engine.
    walk: Arc<dyn WalkEngine>,
    /// Erased repository project engine.
    project: Arc<dyn ProjectEngine>,
}

impl Clone for LanguageConnection {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            build: self.build.clone(),
            walk: Arc::clone(&self.walk),
            project: Arc::clone(&self.project),
        }
    }
}

impl fmt::Debug for LanguageConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageConnection))
            .field(stringify!(name), &self.name)
            .field(stringify!(build), &self.build)
            .finish_non_exhaustive()
    }
}

/// Constructs a `LanguageConnection` from its validated parts.
pub(super) fn construct<W, P>(
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection
where
    W: WalkEngine + 'static,
    P: ProjectEngine + 'static,
{
    LanguageConnection {
        name,
        build,
        walk: Arc::new(walk),
        project: Arc::new(project),
    }
}

/// Borrows the language name from `connection`.
pub(super) const fn get_name(connection: &LanguageConnection) -> &LanguageName {
    &connection.name
}

/// Borrows the language build from `connection`.
pub(super) const fn get_build(connection: &LanguageConnection) -> &LanguageBuild {
    &connection.build
}

/// Borrows the walk engine from `connection`.
pub(super) fn get_walk(connection: &LanguageConnection) -> &dyn WalkEngine {
    connection.walk.as_ref()
}

/// Borrows the project engine from `connection`.
pub(super) fn get_project(connection: &LanguageConnection) -> &dyn ProjectEngine {
    connection.project.as_ref()
}
