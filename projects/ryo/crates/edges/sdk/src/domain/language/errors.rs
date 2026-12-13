//! Refusal variants returned when registering a language into [`super::types::LanguageRegistrations`].

use ryo_language::LanguageName;
use ryo_relations::RelationName;
use thiserror::Error;

/// Refusal returned when registering a language into [`super::types::LanguageRegistrations`] violates
/// uniqueness or capacity invariants.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RegistrationError {
    /// A provider declared an empty or duplicate fixed name.
    #[error(transparent)]
    FixedNames(#[from] ryo_language::FixedNamesError),
    /// A language with the same [`LanguageName`] was already registered.
    #[error("duplicate language registration `{}`", .name.as_ref())]
    DuplicateLanguage {
        /// Conflicting language name.
        name: LanguageName,
    },
    /// Two registered languages declared the same named file relation with incompatible columns.
    #[error(
        "conflicting named relation `{}` between `{}` and `{}`",
        .relation.as_ref(),
        .existing_language.as_ref(),
        .conflicting_language.as_ref()
    )]
    ConflictingNamedRelation {
        /// Conflicting named relation identifier.
        relation: RelationName,
        /// Earlier language that declared the relation.
        existing_language: LanguageName,
        /// Newly registered language with an incompatible column schema.
        conflicting_language: LanguageName,
    },
    /// The registration count exceeded `u32::MAX`.
    // ignore: idiomatic.arch/error-variants-reached - requires registering more than u32::MAX languages in memory
    #[error("language registration capacity exceeded")]
    CapacityExceeded,
}
