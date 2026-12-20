//! Plain data types crossing the `load` port boundary.
use super::constants::{
    LOAD_EMPTY_OUTCOME, LOAD_GROUP_POINT, LOAD_GROUPS_COUNT, LOAD_GROUPS_POINT, LOAD_HIT_OUTCOME,
    LOAD_LOADED_OUTCOME, LOAD_MISS_OUTCOME,
};
use core::ops::{Deref, DerefMut};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{ContextObservation, ContextTable};
use ryo_programs::load::types::{LinkedLanguage, LoadedRules, Parameter};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use std::path::{Path, PathBuf};

/// Lowered rule groups returned in input order by [`super::interface::LoadOutboundPort::load`].
#[repr(transparent)]
#[derive(Default)]
pub(crate) struct LoadedRuleGroups(pub Vec<LoadedRules>);

impl Deref for LoadedRuleGroups {
    type Target = Vec<LoadedRules>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for LoadedRuleGroups {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<LoadedRules>> for LoadedRuleGroups {
    fn from(value: Vec<LoadedRules>) -> Self {
        Self(value)
    }
}

impl From<LoadedRuleGroups> for Vec<LoadedRules> {
    fn from(value: LoadedRuleGroups) -> Self {
        value.0
    }
}

impl FromIterator<LoadedRules> for LoadedRuleGroups {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = LoadedRules>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for LoadedRuleGroups {
    type Item = LoadedRules;
    type IntoIter = std::vec::IntoIter<LoadedRules>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a LoadedRuleGroups {
    type Item = &'a LoadedRules;
    type IntoIter = core::slice::Iter<'a, LoadedRules>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Root directory under which precompiled `.ryopack` files are stored in a `packs/` subdirectory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackCacheDirectory(pub PathBuf);

impl From<PathBuf> for PackCacheDirectory {
    fn from(path: PathBuf) -> Self {
        Self(path)
    }
}

impl AsRef<Path> for PackCacheDirectory {
    fn as_ref(&self) -> &Path {
        self.0.as_path()
    }
}

/// Explicit binary build identity string scoping precompiled `.ryopack` files.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LoadBuildIdentity(pub String);

impl From<String> for LoadBuildIdentity {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for LoadBuildIdentity {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for LoadBuildIdentity {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// How the precompiled rule-pack cache identifies the running binary build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PackBuild {
    /// Inspect the running executable's ELF/Mach-O build ID, falling back to its full BLAKE3 hash.
    Running,
    /// Use a caller-supplied build identity (for deterministic tests and cross-build invalidation).
    Explicit(LoadBuildIdentity),
    /// Disable on-disk pack caching (e.g. when the cache directory or build identity is unavailable).
    Unavailable,
}

/// On-disk location and build identity policy for the precompiled `.ryopack` rule-pack cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackCacheLocation {
    /// Cache root directory hosting the `packs/` subdirectory.
    pub directory: PackCacheDirectory,
    /// Binary build identity policy scoping cached packs.
    pub build: PackBuild,
}

/// Whether on-disk `.ryopack` precompiled rule-pack caching is enabled for a [`super::interface::LoadOutboundPort`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PackCachePolicy {
    /// Disable on-disk pack caching and always lower fresh.
    Disabled,
    /// Persist and restore refusal-free compiled rule packs inside the configured cache location.
    Enabled(PackCacheLocation),
}

/// Canonical 32-byte `blake3` key uniquely identifying one `(LoadBuildIdentity, LoadGroup)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LoadGroupKey(pub(crate) [u8; 32]);

/// Canonical serialized key bytes hashed by the adapter into a [`LoadGroupKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackKeyBytes(pub(crate) Vec<u8>);

/// Owned encoded `.ryopack` frame bytes ready for atomic persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoadPackBytes(pub(crate) Vec<u8>);

/// Why an on-disk `.ryopack` frame was rejected as corrupt, incompatible, or invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadPackFault {
    /// One relation ordinal was not representable or did not identify the original relation.
    InvalidOrdinal,
    /// A group with refusals cannot be persisted.
    SnapshotRefused,
    /// File was shorter than the leading checksum.
    TooShort,
    /// Leading `blake3` digest did not match the body bytes.
    ChecksumMismatch,
    /// Magic header did not match the selected envelope.
    InvalidHeader,
    /// Header length prefix, slice, or group key was truncated.
    Truncated,
    /// Embedded build identity bytes were not valid UTF-8.
    InvalidUtf8,
    /// Embedded build identity did not match the active binary.
    BuildMismatch,
    /// Embedded group key did not match the requested `LoadGroup`.
    KeyMismatch,
    /// Payload serialization or decoding failed, or trailing bytes remained.
    InvalidPayload,
    /// Deserialized snapshot failed domain validation (`restore_programs`).
    InvalidDomain,
}

/// One rule supplied inside a [`LoadPack`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadRule<'a> {
    /// Rule identifier.
    pub rule: &'a RuleId,
    /// Whether this rule is reported or only observed by another rule.
    pub role: RuleRole,
    /// Source text presence for this rule.
    pub text: &'a RuleText,
    /// Bound parameter values.
    pub parameters: &'a [Parameter],
    /// Observation inputs addressed by original load ordinal.
    pub observes: &'a [ContextObservation],
    /// Original load position assigned before grouping or parsing.
    pub ordinal: RuleOrdinal,
    /// Caller-supplied load-time tables for this consumer.
    pub tables: &'a [ContextTable],
}

/// Rules sharing one module catalog inside a [`LoadGroup`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadPack<'a> {
    /// Shared module catalog parsed once.
    pub modules: &'a QueryModuleCatalog,
    /// Rules belonging to `modules`.
    pub rules: &'a [LoadRule<'a>],
}

/// One compatible rule/schema group lowered together in a single `ryo_programs::load::interface::LoadServicePort::load` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadGroup<'a> {
    /// Packs grouped by module catalog.
    pub packs: &'a [LoadPack<'a>],
    /// Referenced host declarations shared by this group.
    pub hosted: &'a [HostedRelation],
    /// Linked language facts consulted during lowering.
    pub languages: &'a [LinkedLanguage],
}

/// Ordered admission envelope of missing compatible rule/schema groups for one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoadGroups<'a> {
    /// Missing compatible groups in first-occurrence order.
    pub groups: &'a [LoadGroup<'a>],
}

/// Measuring points recorded by `load` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadPoint {
    /// Entire [`super::interface::LoadOutboundPort::load`] envelope.
    Groups,
    /// Single group forwarded to `ryo_programs::load::interface::LoadServicePort::load`.
    Group,
}

impl From<LoadPoint> for PointName {
    fn from(point: LoadPoint) -> Self {
        match point {
            LoadPoint::Groups => const { instrumentation::point_literal(LOAD_GROUPS_POINT) },
            LoadPoint::Group => const { instrumentation::point_literal(LOAD_GROUP_POINT) },
        }
    }
}

/// Count names recorded by `load` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadCount {
    /// Number of groups processed.
    Groups,
}

impl From<LoadCount> for CountName {
    fn from(count: LoadCount) -> Self {
        match count {
            LoadCount::Groups => const { instrumentation::count_literal(LOAD_GROUPS_COUNT) },
        }
    }
}

/// Outcome names recorded by `load` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadOutcome {
    /// One or more groups were loaded.
    Loaded,
    /// Zero groups were present in the envelope.
    Empty,
    /// A group was restored from an on-disk precompiled `.ryopack` file.
    Hit,
    /// A group missed the on-disk `.ryopack` cache and compiled fresh.
    Miss,
}

impl From<LoadOutcome> for OutcomeName {
    fn from(outcome: LoadOutcome) -> Self {
        match outcome {
            LoadOutcome::Loaded => const { instrumentation::outcome_literal(LOAD_LOADED_OUTCOME) },
            LoadOutcome::Empty => const { instrumentation::outcome_literal(LOAD_EMPTY_OUTCOME) },
            LoadOutcome::Hit => const { instrumentation::outcome_literal(LOAD_HIT_OUTCOME) },
            LoadOutcome::Miss => const { instrumentation::outcome_literal(LOAD_MISS_OUTCOME) },
        }
    }
}
