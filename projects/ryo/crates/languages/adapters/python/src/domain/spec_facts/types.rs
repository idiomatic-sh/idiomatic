//! Merged module definitions.

use ryo_language::Position;
use std::ops::Deref;
use std::ops::DerefMut;

/// The place of a specification among the fields of its string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpecOrdinal(pub usize);

/// One interpolation of an f-string, with the f-string that owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OwnedField {
    /// The f-string.
    pub owner: Position,
    /// The interpolation.
    pub field: Position,
}

/// Outcome of locating the f-string that owns a format-spec element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecOwner {
    /// Owned by the f-string at this position.
    Owned(Position),
    /// Not inside any f-string.
    Outside,
}

impl From<Option<Position>> for SpecOwner {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(owner) => Self::Owned(owner),
            None => Self::Outside,
        }
    }
}

impl From<SpecOwner> for Option<Position> {
    fn from(value: SpecOwner) -> Self {
        match value {
            SpecOwner::Owned(owner) => Some(owner),
            SpecOwner::Outside => None,
        }
    }
}

/// Reusable buffer of f-string interpolations paired with their owning f-string.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnedFields(pub Vec<OwnedField>);

impl Deref for OwnedFields {
    type Target = Vec<OwnedField>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for OwnedFields {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Outcome of locating a parent interpolation's ordinal inside its owning f-string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParentSpecPlace {
    /// Nested inside the parent interpolation at this ordinal.
    Nested(SpecOrdinal),
    /// Top-level interpolation in the f-string itself.
    TopLevel,
}

impl From<Option<SpecOrdinal>> for ParentSpecPlace {
    fn from(value: Option<SpecOrdinal>) -> Self {
        match value {
            Some(ordinal) => Self::Nested(ordinal),
            None => Self::TopLevel,
        }
    }
}

impl From<ParentSpecPlace> for Option<SpecOrdinal> {
    fn from(value: ParentSpecPlace) -> Self {
        match value {
            ParentSpecPlace::Nested(ordinal) => Some(ordinal),
            ParentSpecPlace::TopLevel => None,
        }
    }
}
