//! Storage representation of a linked `LanguageConnection`.

use super::interface::WalkEngine;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use core::fmt;
use ryo_relations::LanguageName;
use std::sync::Arc;

/// Internal fields of a linked `LanguageConnection`.
pub(super) struct LanguageConnectionState {
    /// Logical language name.
    pub name: LanguageName,
    /// Package build version of the linked language crate.
    pub build: LanguageBuild,
    /// Erased per-file walk engine.
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    pub walk: Arc<dyn WalkEngine>,
    /// Erased repository project engine.
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    pub project: Arc<dyn ProjectEngine>,
}

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection(LanguageConnectionState);

impl From<LanguageConnectionState> for LanguageConnection {
    #[inline]
    fn from(state: LanguageConnectionState) -> Self {
        Self(state)
    }
}

impl AsRef<LanguageConnectionState> for LanguageConnection {
    #[inline]
    fn as_ref(&self) -> &LanguageConnectionState {
        &self.0
    }
}

impl Clone for LanguageConnection {
    fn clone(&self) -> Self {
        Self(LanguageConnectionState {
            name: self.0.name.clone(),
            build: self.0.build.clone(),
            walk: Arc::clone(&self.0.walk),
            project: Arc::clone(&self.0.project),
        })
    }
}

impl fmt::Debug for LanguageConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageConnection))
            .field(stringify!(name), &self.0.name)
            .field(stringify!(build), &self.0.build)
            .finish_non_exhaustive()
    }
}
