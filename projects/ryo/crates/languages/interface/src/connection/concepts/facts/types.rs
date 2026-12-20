//! Outcome collections returned by lazy file fact fills.

use crate::connection::errors::WalkError;
use crate::connection::types::FileRows;
use core::ops::{Deref, DerefMut};

/// Ordered per-relation outcomes produced by a named-fill batch.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedFillOutcomes(pub Vec<Result<FileRows, WalkError>>);

impl Deref for NamedFillOutcomes {
    type Target = Vec<Result<FileRows, WalkError>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for NamedFillOutcomes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Result<FileRows, WalkError>]> for NamedFillOutcomes {
    fn as_ref(&self) -> &[Result<FileRows, WalkError>] {
        &self.0
    }
}

impl From<Vec<Result<FileRows, WalkError>>> for NamedFillOutcomes {
    fn from(value: Vec<Result<FileRows, WalkError>>) -> Self {
        Self(value)
    }
}

impl FromIterator<Result<FileRows, WalkError>> for NamedFillOutcomes {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Result<FileRows, WalkError>>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for NamedFillOutcomes {
    type Item = Result<FileRows, WalkError>;
    type IntoIter = std::vec::IntoIter<Result<FileRows, WalkError>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a NamedFillOutcomes {
    type Item = &'a Result<FileRows, WalkError>;
    type IntoIter = core::slice::Iter<'a, Result<FileRows, WalkError>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<Result<FileRows, WalkError>>> for NamedFillOutcomes {
    fn eq(&self, other: &Vec<Result<FileRows, WalkError>>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[Result<FileRows, WalkError>]> for NamedFillOutcomes {
    fn eq(&self, other: &[Result<FileRows, WalkError>]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[Result<FileRows, WalkError>; N]> for NamedFillOutcomes {
    fn eq(&self, other: &[Result<FileRows, WalkError>; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
