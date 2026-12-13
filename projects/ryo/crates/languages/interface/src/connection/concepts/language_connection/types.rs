//! Storage representation of a linked `LanguageConnection`.

use super::interface::WalkEngine;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use core::fmt;
use ryo_relations::LanguageName;
use std::sync::Arc;

/// Erased engines underpinning every shared connection.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
pub type LinkedWalk<I> = dyn WalkEngine<Instruments = I>;
/// Shared project entry paired with the walk engine.
// ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
pub type LinkedEngine = dyn ProjectEngine;

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection<I> {
    /// Logical language name.
    pub(super) name: LanguageName,
    /// Package build version of the linked language crate.
    pub(super) build: LanguageBuild,
    /// Erased per-file walk engine.
    pub(super) walk: Arc<LinkedWalk<I>>,
    /// Erased repository project engine.
    pub(super) project: Arc<LinkedEngine>,
}

impl<I> Clone for LanguageConnection<I> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            build: self.build.clone(),
            walk: Arc::clone(&self.walk),
            project: Arc::clone(&self.project),
        }
    }
}

impl<I> fmt::Debug for LanguageConnection<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageConnection))
            .field(stringify!(name), &self.name)
            .field(stringify!(build), &self.build)
            .finish_non_exhaustive()
    }
}
