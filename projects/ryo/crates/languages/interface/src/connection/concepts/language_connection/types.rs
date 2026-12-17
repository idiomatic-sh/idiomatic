//! Storage representation of a linked `LanguageConnection`.
use crate::connection::concepts::vocabulary::types::LanguageBuild;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_relations::description::types::LanguageName;
use std::sync::Arc;

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection<W, P> {
    /// Identity shared by both registered engines.
    pub identity: LanguageIdentity,
    /// Selected per-file walk engine.
    pub walk: Arc<W>,
    /// Selected repository project engine.
    pub project: Arc<P>,
}

impl<W, P> Clone for LanguageConnection<W, P> {
    fn clone(&self) -> Self {
        Self {
            identity: self.identity.clone(),
            walk: Arc::clone(&self.walk),
            project: Arc::clone(&self.project),
        }
    }
}

impl<W, P> Debug for LanguageConnection<W, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LanguageConnection))
            .field(stringify!(name), &self.identity.name)
            .field(stringify!(build), &self.identity.build)
            .finish_non_exhaustive()
    }
}

/// Language package name and registered build version.
#[derive(Clone, Debug)]
pub struct LanguageIdentity {
    /// Language selected by the caller.
    pub name: LanguageName,
    /// Version of its implementation.
    pub build: LanguageBuild,
}
