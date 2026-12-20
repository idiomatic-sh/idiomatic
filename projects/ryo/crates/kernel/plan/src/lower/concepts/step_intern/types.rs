//! Types for load-wide literal interning and relation remapping.

use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use rustc_hash::FxHashMap;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::description::types::RelationName;

/// Key identifying a relation declaration across packs of a single load.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationKey {
    /// Relation name as written.
    pub name: RelationName,
    /// Provenance of the relation.
    pub source: RelationSource,
}

/// Load-wide deduplicated list of plan relations.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanRelations(pub Vec<PlanRelation>);

impl core::ops::Deref for PlanRelations {
    type Target = Vec<PlanRelation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PlanRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PlanRelation>> for PlanRelations {
    fn from(value: Vec<PlanRelation>) -> Self {
        Self(value)
    }
}

impl From<PlanRelations> for Vec<PlanRelation> {
    fn from(value: PlanRelations) -> Self {
        value.0
    }
}

impl AsRef<[PlanRelation]> for PlanRelations {
    fn as_ref(&self) -> &[PlanRelation] {
        &self.0
    }
}

impl PartialEq<Vec<PlanRelation>> for PlanRelations {
    fn eq(&self, other: &Vec<PlanRelation>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[PlanRelation; N]> for PlanRelations {
    fn eq(&self, other: &[PlanRelation; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for PlanRelations {
    type Item = PlanRelation;
    type IntoIter = std::vec::IntoIter<PlanRelation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PlanRelations {
    type Item = &'a PlanRelation;
    type IntoIter = std::slice::Iter<'a, PlanRelation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut PlanRelations {
    type Item = &'a mut PlanRelation;
    type IntoIter = std::slice::IterMut<'a, PlanRelation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<PlanRelation> for PlanRelations {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PlanRelation>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PlanRelation> for PlanRelations {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PlanRelation>,
    {
        self.0.extend(iter);
    }
}

/// Deduplication index mapping a load-wide [`RelationKey`] to its [`RelationInput`] ordinal.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RelationIndexMap(pub FxHashMap<RelationKey, RelationInput>);

impl core::ops::Deref for RelationIndexMap {
    type Target = FxHashMap<RelationKey, RelationInput>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for RelationIndexMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<RelationKey, RelationInput>> for RelationIndexMap {
    fn from(value: FxHashMap<RelationKey, RelationInput>) -> Self {
        Self(value)
    }
}

impl IntoIterator for RelationIndexMap {
    type Item = (RelationKey, RelationInput);
    type IntoIter = std::collections::hash_map::IntoIter<RelationKey, RelationInput>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RelationIndexMap {
    type Item = (&'a RelationKey, &'a RelationInput);
    type IntoIter = std::collections::hash_map::Iter<'a, RelationKey, RelationInput>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut RelationIndexMap {
    type Item = (&'a RelationKey, &'a mut RelationInput);
    type IntoIter = std::collections::hash_map::IterMut<'a, RelationKey, RelationInput>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(RelationKey, RelationInput)> for RelationIndexMap {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (RelationKey, RelationInput)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(RelationKey, RelationInput)> for RelationIndexMap {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (RelationKey, RelationInput)>,
    {
        self.0.extend(iter);
    }
}
