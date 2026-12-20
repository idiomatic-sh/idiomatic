//! Capability collections reported by a walk engine.

use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use ryo_relations::catalog::types::OptionalCapability;

/// Optional capabilities promised by a language registration.
#[repr(transparent)]
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OptionalCapabilities(pub Vec<OptionalCapability>);

impl Debug for OptionalCapabilities {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        self.0.fmt(f)
    }
}

impl Deref for OptionalCapabilities {
    type Target = Vec<OptionalCapability>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for OptionalCapabilities {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[OptionalCapability]> for OptionalCapabilities {
    fn as_ref(&self) -> &[OptionalCapability] {
        &self.0
    }
}

impl From<Vec<OptionalCapability>> for OptionalCapabilities {
    fn from(value: Vec<OptionalCapability>) -> Self {
        Self(value)
    }
}

impl FromIterator<OptionalCapability> for OptionalCapabilities {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = OptionalCapability>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for OptionalCapabilities {
    type Item = OptionalCapability;
    type IntoIter = std::vec::IntoIter<OptionalCapability>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a OptionalCapabilities {
    type Item = &'a OptionalCapability;
    type IntoIter = core::slice::Iter<'a, OptionalCapability>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<OptionalCapability>> for OptionalCapabilities {
    fn eq(&self, other: &Vec<OptionalCapability>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[OptionalCapability]> for OptionalCapabilities {
    fn eq(&self, other: &[OptionalCapability]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[OptionalCapability; N]> for OptionalCapabilities {
    fn eq(&self, other: &[OptionalCapability; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
