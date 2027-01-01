//! Failures emitted while lowering and physically compiling unified query packs.

use ryo_operators::compare::errors::PlanCompileError;
use ryo_operators::direct_match::errors::DirectCompileError;
use ryo_plan::query_builder::errors::QueryPackBuildError;

/// Failure raised while compiling a single-language or multi-language query pack.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CompileError {
    /// The language provider returned an empty or whitespace-only `provider_identity()`.
    #[error("provider_identity() must be non-empty for warm-cache isolation")]
    EmptyProviderIdentity,
    /// Zero language providers were registered on the engine.
    #[error("engine requires at least one registered language provider")]
    EmptyLanguages,
    /// Registered language names contained a blank or duplicate entry.
    #[error("registered language names must be non-blank and unique")]
    DuplicateLanguageName,
    /// Rule pack contained zero rules.
    #[error("query pack must contain at least one rule")]
    EmptyRulePack,
    /// A rule declared a blank name.
    #[error("rule name must not be blank")]
    BlankRule,
    /// Provider vocabulary `node_kinds` exceeded its declared kinds list length.
    #[error("provider vocabulary node_kinds exceeds kinds length")]
    InvalidVocabulary,
    /// A clause targeted a language name not registered on the executing engine.
    #[error("rule '{rule}' references unregistered language '{language}'")]
    UnknownLanguage {
        /// Name of the failing rule.
        rule: Box<str>,
        /// Unregistered language identifier requested by the clause.
        language: Box<str>,
    },
    /// A syntax clause omitted an explicit language on a multi-language engine.
    #[error(
        "rule '{rule}' uses AST syntax without explicit Selector::lang(...) on a multi-language engine"
    )]
    AmbiguousLanguage {
        /// Name of the failing rule.
        rule: Box<str>,
    },
    /// Stage-1 query pattern planning failed.
    #[error("stage-1 query pattern planning failed: rule '{rule}': {}", .detail.error)]
    PatternPlanFailed {
        /// Name of the failing rule.
        rule: Box<str>,
        /// Underlying pack build error carrying the exact `QueryBuildError`.
        #[source]
        detail: Box<QueryPackBuildError>,
    },
    /// Multi-stage query compare planning failed.
    #[error("multi-stage query planning failed: rule '{rule}': {}", .detail.error)]
    ComparePlanFailed {
        /// Name of the failing rule.
        rule: Box<str>,
        /// Underlying pack build error carrying the exact `QueryBuildError`.
        #[source]
        detail: Box<QueryPackBuildError>,
    },
    /// Two rules extracted the same relation name with incompatible schemas.
    #[error("conflicting extracted relation schema across rules")]
    ConflictingExtractSchema,
    /// Stage-1 physical direct-match compilation failed.
    #[error(transparent)]
    Direct(#[from] DirectCompileError),
    /// Stage-2 extraction or comparison physical compilation failed.
    #[error(transparent)]
    Compare(#[from] PlanCompileError),
    /// An extracted relation used the reserved built-in name `files`.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Rule ordinal map length disagreed with compiled Stage-1 or Stage-2 plan count.
    #[error("rule ordinal map length does not match compiled plan count")]
    RuleOrdinalMismatch,
}
