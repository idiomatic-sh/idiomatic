//! Plain data types for observation input admission.
use crate::check::types::ObservationBindingName;
use std::collections::BTreeSet;

/// Bound observation names already admitted in the current request.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeenObservationBindings<'a>(pub BTreeSet<&'a ObservationBindingName>);

impl<'a> core::ops::Deref for SeenObservationBindings<'a> {
    type Target = BTreeSet<&'a ObservationBindingName>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for SeenObservationBindings<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> From<BTreeSet<&'a ObservationBindingName>> for SeenObservationBindings<'a> {
    fn from(value: BTreeSet<&'a ObservationBindingName>) -> Self {
        Self(value)
    }
}

impl<'a> From<SeenObservationBindings<'a>> for BTreeSet<&'a ObservationBindingName> {
    fn from(value: SeenObservationBindings<'a>) -> Self {
        value.0
    }
}

impl<'a> IntoIterator for SeenObservationBindings<'a> {
    type Item = &'a ObservationBindingName;
    type IntoIter = std::collections::btree_set::IntoIter<&'a ObservationBindingName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, 'b> IntoIterator for &'b SeenObservationBindings<'a> {
    type Item = &'b &'a ObservationBindingName;
    type IntoIter = std::collections::btree_set::Iter<'b, &'a ObservationBindingName>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> FromIterator<&'a ObservationBindingName> for SeenObservationBindings<'a> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = &'a ObservationBindingName>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<'a> Extend<&'a ObservationBindingName> for SeenObservationBindings<'a> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = &'a ObservationBindingName>,
    {
        self.0.extend(iter);
    }
}
