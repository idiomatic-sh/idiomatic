//! Storage representation of a linked `LanguageConnection`.

use super::interface::WalkEngine;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use core::fmt;
use ryo_relations::description::types::LanguageName;
use std::sync::Arc;

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection<I> {
    /// Logical language name.
    pub(super) name: LanguageName,
    /// Package build version of the linked language crate.
    pub(super) build: LanguageBuild,
    /// Erased per-file walk engine.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
    pub(super) walk: Arc<dyn WalkEngine<Instruments = I>>,
    /// Erased repository project engine.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
    pub(super) project: Arc<dyn ProjectEngine>,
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
