//! Plain collection of linked `LanguageConnection` values.

use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::LanguageConnection;
use core::ops::{Deref, DerefMut};
use ryo_relations::description::types::LanguageName;
use std::collections::BTreeMap;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Debug)]
pub struct Languages<W, P>(pub Vec<LanguageConnection<W, P>>);

/// Sorted directory skip index mapping each skipped directory to the languages that declare it.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedDirectories<'a>(pub BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>);

impl<'a> Deref for SkippedDirectories<'a> {
    type Target = BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SkippedDirectories<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> IntoIterator for SkippedDirectories<'a> {
    type Item = (SkippedDirectory, Vec<&'a LanguageName>);
    type IntoIter = std::collections::btree_map::IntoIter<SkippedDirectory, Vec<&'a LanguageName>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'b, 'a> IntoIterator for &'b SkippedDirectories<'a> {
    type Item = (&'b SkippedDirectory, &'b Vec<&'a LanguageName>);
    type IntoIter = std::collections::btree_map::Iter<'b, SkippedDirectory, Vec<&'a LanguageName>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> From<BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>> for SkippedDirectories<'a> {
    fn from(value: BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>) -> Self {
        Self(value)
    }
}

impl<'a> PartialEq<BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>> for SkippedDirectories<'a> {
    fn eq(&self, other: &BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>) -> bool {
        self.0 == *other
    }
}
