//! The types of the `conditions` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::rust_targets::types::Platform;
use std::collections::BTreeSet;
use std::collections::btree_set::IntoIter as BTreeSetIntoIter;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::ops::{Deref, DerefMut};

/// A platform condition as Cargo shows it: a triple as it is, a `cfg(...)` expression with one space after a comma and around an `=`; empty when there is none.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PlatformCondition(pub Box<str>);

impl Deref for PlatformCondition {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for PlatformCondition {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Outstanding platform specs waiting to be normalized.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PendingPlatforms(pub(crate) BTreeSet<Platform>);

impl Deref for PendingPlatforms {
    type Target = BTreeSet<Platform>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for PendingPlatforms {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for PendingPlatforms {
    type Item = Platform;
    type IntoIter = BTreeSetIntoIter<Platform>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<BTreeSet<Platform>> for PendingPlatforms {
    fn from(value: BTreeSet<Platform>) -> Self {
        Self(value)
    }
}
