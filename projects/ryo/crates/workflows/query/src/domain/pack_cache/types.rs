//! Pure data types for `.ryopack` cache key derivation, binary wire encoding, and checksummed framing.

use super::constants::VERSION_BYTES;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::snapshot::schema::SnapshotWord;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{ContextObservation, ContextTable};
use ryo_programs::load::types::{LinkedLanguage, Parameter};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::ColumnName;

/// Binary build identity scoping precompiled `.ryopack` keys and frame headers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackBuildIdentity(pub(crate) String);

impl From<String> for PackBuildIdentity {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for PackBuildIdentity {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for PackBuildIdentity {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

/// Canonical 32-byte `blake3` key uniquely identifying one `(PackBuildIdentity, PackGroup)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackGroupKey(pub(crate) [u8; 32]);

/// Canonical byte representation of one `(PackVersion, PackBuildIdentity, PackGroup)` prior to hashing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CanonicalKeyBytes(pub(crate) Vec<u8>);

/// Owned encoded `.ryopack` frame bytes ready for persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncodedPack(pub(crate) Vec<u8>);

/// Why a `.ryopack` frame was rejected as corrupt, incompatible, or invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PackFrameFault {
    /// One relation ordinal was not representable or did not identify the original relation.
    InvalidOrdinal,
    /// A group with refusals cannot be persisted.
    SnapshotRefused,
    /// Magic header did not match the selected envelope.
    InvalidHeader,
    /// Header length prefix, slice, or group key was truncated.
    Truncated,
    /// Embedded build identity bytes were not valid UTF-8.
    InvalidUtf8,
    /// Embedded build identity did not match the active binary.
    BuildMismatch,
    /// Embedded group key did not match the requested group.
    KeyMismatch,
    /// Payload serialization or decoding failed, or trailing bytes remained.
    InvalidPayload,
    /// Deserialized snapshot failed domain validation (`restore_programs`).
    InvalidDomain,
}

/// One rule supplied inside a [`PackBundle`] for cache key derivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CachedPackRule<'a> {
    /// Rule identifier.
    pub(crate) rule: &'a RuleId,
    /// Whether this rule is reported or only observed by another rule.
    pub(crate) role: RuleRole,
    /// Source text presence for this rule.
    pub(crate) text: &'a RuleText,
    /// Bound parameter values.
    pub(crate) parameters: &'a [Parameter],
    /// Observation inputs addressed by original load ordinal.
    pub(crate) observes: &'a [ContextObservation],
    /// Original load position assigned before grouping or parsing.
    pub(crate) ordinal: RuleOrdinal,
    /// Caller-supplied load-time tables for this consumer.
    pub(crate) tables: &'a [ContextTable],
}

/// Rules sharing one module catalog inside a [`PackGroup`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackBundle<'a> {
    /// Shared module catalog parsed once.
    pub(crate) modules: &'a QueryModuleCatalog,
    /// Rules belonging to `modules`.
    pub(crate) rules: &'a [CachedPackRule<'a>],
}

/// One compatible rule/schema group hashed into a [`PackGroupKey`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackGroup<'a> {
    /// Packs grouped by module catalog.
    pub(crate) packs: &'a [PackBundle<'a>],
    /// Referenced host declarations shared by this group.
    pub(crate) hosted: &'a [HostedRelation],
    /// Linked language facts consulted during lowering.
    pub(crate) languages: &'a [LinkedLanguage],
}

/// A pack persists the catalog's logical calls and the prepared graph's physical calls separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallPool {
    /// Physical calls referenced by the prepared nodes.
    Prepared,
    /// Logical calls referenced by admitted rules.
    Catalog,
}

/// Why a `.ryopack` binary payload failed decoding before domain restoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PackDecodeFault {
    /// Encoded payload failed to deserialize or left trailing unconsumed bytes.
    InvalidPayload,
    /// Deserialized payload failed domain validation (`Relation`, ordinal overflow, etc.).
    InvalidDomain,
}

/// One fixed-width version label in a rule-pack cache address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VersionLabel(pub(crate) [u8; VERSION_BYTES]);

/// Decoded list of [`ColumnName`] values read from a `.ryopack` payload.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedColumns(pub(crate) Vec<ColumnName>);

/// Decoded list of [`OutputColumn`] values read from a `.ryopack` payload.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedOutputColumns(pub(crate) Vec<OutputColumn>);

/// Decoded list of [`SnapshotWord`] values read from a `.ryopack` payload.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedSnapshotWords(pub(crate) Vec<SnapshotWord>);

/// Result of resolving a wire relation ordinal in a [`super::concepts::pack_relations::interface::PackRelationsServicePort`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PackRelationLookup {
    /// Wire ordinal resolved to a catalog relation.
    Found(Relation),
    /// Wire ordinal fell outside the catalog.
    #[default]
    Missing,
}

impl From<Option<Relation>> for PackRelationLookup {
    fn from(value: Option<Relation>) -> Self {
        match value {
            Some(relation) => Self::Found(relation),
            None => Self::Missing,
        }
    }
}

impl From<PackRelationLookup> for Option<Relation> {
    fn from(value: PackRelationLookup) -> Self {
        match value {
            PackRelationLookup::Found(relation) => Some(relation),
            PackRelationLookup::Missing => None,
        }
    }
}

/// Stable version labels shared by compatible roots. A byte-incompatible codec must
/// choose a distinct label so its files never evict another format at the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackVersion {
    /// Outer envelope layout. The build identity scopes domain semantics.
    pub(crate) frame: VersionLabel,
    /// Encoded snapshot layout.
    pub(crate) payload: VersionLabel,
}

/// Wire format.
#[derive(Clone)]
pub(crate) struct PreparedWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    pub(crate) wire: W,
    /// Operator primitives shared by both pool formats.
    pub(crate) operators: O,
}
/// `PreparedInstructions`.
#[derive(Clone)]
pub(crate) struct PreparedInstructions<L, S> {
    /// Logical and prepared operator calls.
    pub(crate) calls: L,
    /// Prepared operations and scalar expressions.
    pub(crate) steps: S,
}
/// Plan pools.
#[derive(Clone)]
pub(crate) struct PreparedPlanPools<PreparedInstructions, P> {
    /// `PreparedInstructions`.
    pub(crate) instructions: PreparedInstructions,
    /// Syntax prefixes shared by the plan.
    pub(crate) prefixes: P,
}
/// Plan format.
#[derive(Clone)]
pub(crate) struct PreparedPlanFormat<PreparedWireFormat, PreparedPlanPools> {
    /// Wire format.
    pub(crate) encoding: PreparedWireFormat,
    /// Plan pools.
    pub(crate) pools: PreparedPlanPools,
}
