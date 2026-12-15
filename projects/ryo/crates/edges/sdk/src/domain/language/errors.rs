//! Errors returned by language registration.
use ryo_language::{FixedNamesError, LanguageName};
use ryo_relations::description::types::RelationName;
use thiserror::Error;

/// A language registration violated a naming, schema or capacity constraint.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum RegistrationError {
    /// A provider declared an empty or duplicate fixed name.
    #[error(transparent)]
    FixedNames(#[from] FixedNamesError),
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
    /// The next zero-based language ordinal exceeds `u32::MAX`.
    #[error("language registration capacity exceeded")]
    CapacityExceeded,
}
