//! Data types for crossing demand proofs.

use crate::partition::types::NodeDemand;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use std::collections::BTreeMap;

/// Keyed node demand proved for a crossing step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyedDemand {
    /// Source column carrying the demanded node key.
    pub column: ColumnNumber,
    /// Over-approximation of demanded node values.
    pub nodes: NodeDemand,
}

/// Whether a select or scalar expression cannot fail dynamically on any row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DemandTotality {
    /// Cannot fail dynamically on a row.
    Total,
    /// May fail or refuse dynamically on a row.
    Partial,
}

/// Proven ancestor domain step per crossing child-edge source step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AncestorDomains(pub BTreeMap<StepNumber, StepNumber>);

impl core::ops::Deref for AncestorDomains {
    type Target = BTreeMap<StepNumber, StepNumber>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for AncestorDomains {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<StepNumber, StepNumber>> for AncestorDomains {
    fn from(value: BTreeMap<StepNumber, StepNumber>) -> Self {
        Self(value)
    }
}

impl From<AncestorDomains> for BTreeMap<StepNumber, StepNumber> {
    fn from(value: AncestorDomains) -> Self {
        value.0
    }
}

impl IntoIterator for AncestorDomains {
    type Item = (StepNumber, StepNumber);
    type IntoIter = std::collections::btree_map::IntoIter<StepNumber, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a AncestorDomains {
    type Item = (&'a StepNumber, &'a StepNumber);
    type IntoIter = std::collections::btree_map::Iter<'a, StepNumber, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut AncestorDomains {
    type Item = (&'a StepNumber, &'a mut StepNumber);
    type IntoIter = std::collections::btree_map::IterMut<'a, StepNumber, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(StepNumber, StepNumber)> for AncestorDomains {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (StepNumber, StepNumber)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(StepNumber, StepNumber)> for AncestorDomains {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (StepNumber, StepNumber)>,
    {
        self.0.extend(iter);
    }
}

/// Proven keyed node domains indexed by crossing input step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyedDomains(pub BTreeMap<StepNumber, KeyedDemand>);

impl core::ops::Deref for KeyedDomains {
    type Target = BTreeMap<StepNumber, KeyedDemand>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for KeyedDomains {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<StepNumber, KeyedDemand>> for KeyedDomains {
    fn from(value: BTreeMap<StepNumber, KeyedDemand>) -> Self {
        Self(value)
    }
}

impl From<KeyedDomains> for BTreeMap<StepNumber, KeyedDemand> {
    fn from(value: KeyedDomains) -> Self {
        value.0
    }
}

impl IntoIterator for KeyedDomains {
    type Item = (StepNumber, KeyedDemand);
    type IntoIter = std::collections::btree_map::IntoIter<StepNumber, KeyedDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a KeyedDomains {
    type Item = (&'a StepNumber, &'a KeyedDemand);
    type IntoIter = std::collections::btree_map::Iter<'a, StepNumber, KeyedDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut KeyedDomains {
    type Item = (&'a StepNumber, &'a mut KeyedDemand);
    type IntoIter = std::collections::btree_map::IterMut<'a, StepNumber, KeyedDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(StepNumber, KeyedDemand)> for KeyedDomains {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (StepNumber, KeyedDemand)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(StepNumber, KeyedDemand)> for KeyedDomains {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (StepNumber, KeyedDemand)>,
    {
        self.0.extend(iter);
    }
}

/// Proven reachable node bounds indexed by crossing input step.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReachDomains(pub BTreeMap<StepNumber, NodeDemand>);

impl core::ops::Deref for ReachDomains {
    type Target = BTreeMap<StepNumber, NodeDemand>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ReachDomains {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<StepNumber, NodeDemand>> for ReachDomains {
    fn from(value: BTreeMap<StepNumber, NodeDemand>) -> Self {
        Self(value)
    }
}

impl From<ReachDomains> for BTreeMap<StepNumber, NodeDemand> {
    fn from(value: ReachDomains) -> Self {
        value.0
    }
}

impl IntoIterator for ReachDomains {
    type Item = (StepNumber, NodeDemand);
    type IntoIter = std::collections::btree_map::IntoIter<StepNumber, NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ReachDomains {
    type Item = (&'a StepNumber, &'a NodeDemand);
    type IntoIter = std::collections::btree_map::Iter<'a, StepNumber, NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ReachDomains {
    type Item = (&'a StepNumber, &'a mut NodeDemand);
    type IntoIter = std::collections::btree_map::IterMut<'a, StepNumber, NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(StepNumber, NodeDemand)> for ReachDomains {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (StepNumber, NodeDemand)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(StepNumber, NodeDemand)> for ReachDomains {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (StepNumber, NodeDemand)>,
    {
        self.0.extend(iter);
    }
}
