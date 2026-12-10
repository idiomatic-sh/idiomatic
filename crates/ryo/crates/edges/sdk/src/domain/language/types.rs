//! Concrete [`LanguageRegistrations`] bundle implementing [`LanguageRegistration`] with
//! duplicate-language, conflicting-named-relation, and ordinal-overflow checks.

use core::error::Error;
use core::fmt;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    LanguageBuild, LanguageConnection, LanguageName, LanguageNumber, LanguageRegistration,
    NumberedWalk, ProjectEngine, WalkEngine as _,
};
use ryo_relations::RelationName;
use ryo_table::{ColumnName, ShapeColumn};
use std::sync::Arc;

/// Refusal returned when registering a language into [`LanguageRegistrations`] violates uniqueness
/// or capacity invariants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistrationError {
    /// A language with the same [`LanguageName`] was already registered.
    DuplicateLanguage {
        /// Conflicting language name.
        name: LanguageName,
    },
    /// Two registered languages declared the same named file relation with incompatible columns.
    ConflictingNamedRelation {
        /// Conflicting named relation identifier.
        relation: RelationName,
        /// Earlier language that declared the relation.
        existing_language: LanguageName,
        /// Newly registered language with an incompatible column schema.
        conflicting_language: LanguageName,
    },
    /// The registration count exceeded `u32::MAX`.
    CapacityExceeded,
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateLanguage { name } => {
                write!(f, "duplicate language registration `{}`", name.as_ref())
            }
            Self::ConflictingNamedRelation {
                relation,
                existing_language,
                conflicting_language,
            } => write!(
                f,
                "conflicting named relation `{}` between `{}` and `{}`",
                relation.as_ref(),
                existing_language.as_ref(),
                conflicting_language.as_ref()
            ),
            Self::CapacityExceeded => f.write_str("language registration capacity exceeded"),
        }
    }
}

impl Error for RegistrationError {}

/// Extracts the column schema of a [`ryo_language::FileRelation`] for conflict comparison.
fn relation_columns(relation: &ryo_language::FileRelation) -> Vec<ShapeColumn> {
    relation
        .columns
        .iter()
        .map(|col| ShapeColumn {
            name: ColumnName::from(String::from(<&str>::from(col.name))),
            kind: col.kind,
        })
        .collect()
}

/// Ordered bundle of registered language providers passed into SDK lint, run, and validate calls.
pub struct LanguageRegistrations<K: Instruments = InstrumentsOff> {
    /// Registered language connections in registration order.
    connections: Vec<LanguageConnection>,
    /// Marker tying the registration handle to the caller's measurement kit type.
    kit: PhantomData<K>,
}

impl<K: Instruments> LanguageRegistrations<K> {
    /// Registers one language whose `NumberedWalk` uses this bundle's exact measurement kit `K`.
    ///
    /// # Errors
    ///
    /// Returns [`RegistrationError`] if `name` is already registered, if any named relation
    /// conflicts in columns with an earlier language, or if registration capacity is exceeded.
    pub fn register_walk<W, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, K>,
        project: P,
    ) -> Result<LanguageNumber, RegistrationError>
    where
        W: WalkUseCase,
        P: ProjectEngine + 'static,
    {
        self.push_checked(name, build, walk, project)
    }

    /// Returns the registered language connections in registration order.
    #[must_use = "inspect or forward the registered language connections"]
    pub(crate) fn registered(&self) -> &[LanguageConnection] {
        &self.connections
    }

    /// Consumes the bundle and returns a shared immutable slice of its registered connections.
    #[must_use = "share the registered language connections across openers and language ports"]
    pub(crate) fn into_shared(self) -> Arc<[LanguageConnection]> {
        Arc::from(self.connections)
    }

    /// Validates uniqueness and named-relation compatibility before appending a new connection.
    fn push_checked<W, I, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I>,
        project: P,
    ) -> Result<LanguageNumber, RegistrationError>
    where
        W: WalkUseCase,
        I: Instruments,
        P: ProjectEngine + 'static,
    {
        if self
            .connections
            .iter()
            .any(|existing| existing.name() == &name)
        {
            return Err(RegistrationError::DuplicateLanguage { name });
        }
        let incoming_named = walk.named_declarations();
        for incoming in incoming_named {
            let incoming_name = RelationName::from(String::from(<&str>::from(incoming.name)));
            let incoming_cols = relation_columns(incoming);
            for existing in &self.connections {
                for existing_rel in existing.walk().named_declarations() {
                    let existing_name =
                        RelationName::from(String::from(<&str>::from(existing_rel.name)));
                    if existing_name == incoming_name
                        && relation_columns(existing_rel) != incoming_cols
                    {
                        return Err(RegistrationError::ConflictingNamedRelation {
                            relation: incoming_name,
                            existing_language: existing.name().clone(),
                            conflicting_language: name,
                        });
                    }
                }
            }
        }
        let raw = u32::try_from(self.connections.len())
            .map_err(|_overflow| RegistrationError::CapacityExceeded)?;
        let ordinal = LanguageNumber::from(raw);
        self.connections
            .push(LanguageConnection::new(name, build, walk, project));
        Ok(ordinal)
    }
}

impl<K: Instruments> Default for LanguageRegistrations<K> {
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            kit: PhantomData,
        }
    }
}

impl<K: Instruments> Clone for LanguageRegistrations<K> {
    fn clone(&self) -> Self {
        Self {
            connections: self.connections.clone(),
            kit: PhantomData,
        }
    }
}

impl<K: Instruments> fmt::Debug for LanguageRegistrations<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(LanguageRegistrations))
            .field(stringify!(connections), &self.connections.len())
            .finish()
    }
}

impl<K: Instruments> LanguageRegistration for LanguageRegistrations<K> {
    type Registered = Result<LanguageNumber, RegistrationError>;

    fn register<W, I, P>(
        &mut self,
        name: LanguageName,
        build: LanguageBuild,
        walk: NumberedWalk<W, I>,
        project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase,
        I: Instruments,
        P: ProjectEngine + 'static,
    {
        self.push_checked(name, build, walk, project)
    }
}
