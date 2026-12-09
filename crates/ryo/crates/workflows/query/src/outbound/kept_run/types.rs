//! Plain data types crossing the `kept_run` port boundary.

use super::constants::{
    KEPT_RUN_KEEP_POINT, KEPT_RUN_LOOKUP_POINT, KEPT_RUN_OPENED_OUTCOME,
    KEPT_RUN_PUBLISHED_OUTCOME, KEPT_RUN_REFUSED_OUTCOME, KEPT_RUN_SCOPES_COUNT,
    KEPT_RUN_SKIPPED_OUTCOME,
};
use crate::outbound::cache::types::{KeptKey, KeptRecord, KeptScope};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::{FilePath, LanguageBuild, RootPath};
use ryo_relations::LanguageName;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// Exact parser configuration text distinguishing registered language providers.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScopeConfiguration(pub Box<str>);

impl From<String> for ScopeConfiguration {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for ScopeConfiguration {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl AsRef<str> for ScopeConfiguration {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for ScopeConfiguration {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Linked language identity framed into a scope key to prevent cross-build collisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeLanguage {
    /// Registered language name in connection order.
    pub name: LanguageName,
    /// Build identifier of the language provider.
    pub build: LanguageBuild,
    /// Parser configuration distinguishing incompatible registrations.
    pub configuration: ScopeConfiguration,
}

/// Positional index identifying a request slot within a runnable batch.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScopeIndex(pub usize);

impl From<usize> for ScopeIndex {
    fn from(index: usize) -> Self {
        Self(index)
    }
}

impl From<ScopeIndex> for usize {
    fn from(index: ScopeIndex) -> Self {
        index.0
    }
}

/// Plain request metadata framed to derive a request's scope key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeInputs {
    /// Registered languages in connection order.
    pub languages: Vec<ScopeLanguage>,
    /// Active source language for the request.
    pub source_language: LanguageName,
    /// Request root directory.
    pub root: RootPath,
    /// Sorted listed file paths covered by the request.
    pub listed: Vec<FilePath>,
}

/// Outcome of looking up a cached scope or file record in a [`super::interface::KeptCall`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeptLookup {
    /// Matching record found in the call's snapshot.
    Hit(KeptRecord),
    /// No matching record present in the snapshot.
    Miss,
}

/// One completed scope update emitted during a runnable batch for persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeChange {
    /// Batch slot index that produced this scope.
    pub index: ScopeIndex,
    /// Digest key identifying this request scope.
    pub key: KeptKey,
    /// Whole-request and per-file records to retain under `key`.
    pub scope: KeptScope,
}

/// Measuring points recorded by `kept_run` adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeptRunPoint {
    /// Opening one call-local snapshot.
    Lookup,
    /// Publishing changed scopes at the end of a call.
    Keep,
}

impl From<KeptRunPoint> for PointName {
    fn from(point: KeptRunPoint) -> Self {
        match point {
            KeptRunPoint::Lookup => KEPT_RUN_LOOKUP_POINT,
            KeptRunPoint::Keep => KEPT_RUN_KEEP_POINT,
        }
    }
}

/// Count names recorded by `kept_run` adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeptRunCount {
    /// Number of scopes present in the snapshot or change batch.
    Scopes,
}

impl From<KeptRunCount> for CountName {
    fn from(count: KeptRunCount) -> Self {
        match count {
            KeptRunCount::Scopes => KEPT_RUN_SCOPES_COUNT,
        }
    }
}

/// Outcome names recorded by `kept_run` adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeptRunOutcome {
    /// Snapshot opened from backing store.
    Opened,
    /// Changed scopes published to backing store.
    Published,
    /// No-op (adapter disabled or no changed scopes).
    Skipped,
    /// Backing store returned [`crate::outbound::cache::errors::CacheError`].
    Refused,
}

impl From<KeptRunOutcome> for OutcomeName {
    fn from(outcome: KeptRunOutcome) -> Self {
        match outcome {
            KeptRunOutcome::Opened => KEPT_RUN_OPENED_OUTCOME,
            KeptRunOutcome::Published => KEPT_RUN_PUBLISHED_OUTCOME,
            KeptRunOutcome::Skipped => KEPT_RUN_SKIPPED_OUTCOME,
            KeptRunOutcome::Refused => KEPT_RUN_REFUSED_OUTCOME,
        }
    }
}
