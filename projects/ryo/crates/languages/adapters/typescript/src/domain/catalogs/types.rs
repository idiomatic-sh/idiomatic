//! The types of the `catalogs` concept: plain data with no inherent impl.

use crate::domain::packages::types::PackageName;
use core::ops::{Deref, DerefMut};
use ryo_language::connection::concepts::manifest::types::Refused;
use std::collections::BTreeMap;
use std::collections::btree_map::IntoIter as BTreeMapIntoIter;
use std::vec::IntoIter as VecIntoIter;

/// Unqualified package name extracted from a manifest override key, or `Other`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OverriddenPackage {
    /// Unqualified package name extracted from the override key.
    Named(PackageName),
    /// The override key targets a nested selector or invalid pattern.
    Other,
}

impl From<Option<PackageName>> for OverriddenPackage {
    fn from(value: Option<PackageName>) -> Self {
        match value {
            Some(name) => Self::Named(name),
            None => Self::Other,
        }
    }
}

impl From<OverriddenPackage> for Option<PackageName> {
    fn from(value: OverriddenPackage) -> Self {
        match value {
            OverriddenPackage::Named(name) => Some(name),
            OverriddenPackage::Other => None,
        }
    }
}

/// Raw catalog entries mapping package names to version ranges.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CatalogEntries<Name, Range>(pub BTreeMap<Name, Range>);

impl<Name, Range> Deref for CatalogEntries<Name, Range> {
    type Target = BTreeMap<Name, Range>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<Name, Range> DerefMut for CatalogEntries<Name, Range> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<Name, Range> IntoIterator for CatalogEntries<Name, Range> {
    type Item = (Name, Range);
    type IntoIter = BTreeMapIntoIter<Name, Range>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<Name, Range> From<BTreeMap<Name, Range>> for CatalogEntries<Name, Range> {
    fn from(value: BTreeMap<Name, Range>) -> Self {
        Self(value)
    }
}

/// Unresolved catalog reference refusals collected during workspace resolution.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CatalogRefusals(pub Vec<Refused>);

impl Deref for CatalogRefusals {
    type Target = Vec<Refused>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for CatalogRefusals {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for CatalogRefusals {
    type Item = Refused;
    type IntoIter = VecIntoIter<Refused>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<Vec<Refused>> for CatalogRefusals {
    fn from(value: Vec<Refused>) -> Self {
        Self(value)
    }
}
