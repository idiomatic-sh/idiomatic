//! Failures emitted while lowering and physically compiling query packs.

use ryo_operators::compare::errors::CompareCompileError;
use ryo_operators::direct_match::errors::DirectCompileError;

/// Failure raised while compiling a Stage-1 pack or 2-stage multi-file query.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CompileError {
    /// The language provider returned an empty or whitespace-only `provider_identity()`.
    #[error("provider_identity() must be non-empty for warm-cache isolation")]
    EmptyProviderIdentity,
    /// Rule pack contained zero rules.
    #[error("query pack must contain at least one rule")]
    EmptyRulePack,
    /// A rule declared a blank name or blank RyoQL source.
    #[error("rule name and source must not be blank")]
    BlankRule,
    /// Provider vocabulary `node_kinds` exceeded its declared kinds list length.
    #[error("provider vocabulary node_kinds exceeds kinds length")]
    InvalidVocabulary,
    /// Stage-1 RyoQL pattern planning failed.
    #[error("stage-1 query pattern planning failed")]
    PatternPlanFailed,
    /// Multi-stage RyoQL compare planning failed.
    #[error("multi-stage query planning failed")]
    ComparePlanFailed,
    /// Two rules extracted the same relation name with incompatible schemas.
    #[error("conflicting extracted relation schema across rules")]
    ConflictingExtractSchema,
    /// Stage-1 physical direct-match compilation failed.
    #[error(transparent)]
    Direct(#[from] DirectCompileError),
    /// Stage-2 extraction or comparison physical compilation failed.
    #[error(transparent)]
    Compare(#[from] CompareCompileError),
    /// An extracted or hosted relation used the reserved built-in name `files`.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Two extracted or hosted relations declared the same name.
    #[error("duplicate relation name declared in query specification")]
    DuplicateRelationName,
    /// A hosted relation declared a blank or duplicate column name.
    #[error("hosted relation schema is invalid")]
    InvalidHostedRelation,
    /// Rule ordinal map length disagreed with compiled Stage-1 or Stage-2 plan count.
    #[error("rule ordinal map length does not match compiled plan count")]
    RuleOrdinalMismatch,
}
