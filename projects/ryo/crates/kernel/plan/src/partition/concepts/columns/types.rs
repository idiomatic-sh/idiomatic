//! Data types for column lookup, step indexing, and select expression resolution.

use ryo_operators::compare::types::PlanExpression;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Locality classification for one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locality {
    /// Step runs per file.
    Local,
    /// Step runs across files.
    Wide,
}

/// Reachability of a step during backward graph walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepReach {
    /// Not yet reached from the walk roots.
    Unreached,
    /// Reached from a walk root.
    Reached,
}

/// Whether a step produces source-independent constant rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constantness {
    /// Output is independent of file rows.
    Constant,
    /// Output depends on file or project rows.
    Varied,
}

/// Whether two shapes share identical column names in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeMatch {
    /// Exact same column names in order.
    Same,
    /// Column counts or names differ.
    Different,
}

/// Resolved source slot, column ordinal, and kind for a select column reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedColumn {
    /// Position in `SelectArguments::sources`.
    pub source: Count,
    /// Column ordinal in that source's output shape.
    pub column: ColumnNumber,
    /// Cell kind of that column.
    pub kind: CellKind,
}

/// Two resolved columns compared for equality in a select filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EqualityPair {
    /// Left operand column.
    pub left: ResolvedColumn,
    /// Right operand column.
    pub right: ResolvedColumn,
}

/// File-subject propagation lattice for one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectUse {
    /// No downstream consumer observed yet.
    Unseen,
    /// Multiple or non-file uses require every row.
    Whole,
    /// Every downstream use preserves this file column.
    File(ColumnNumber),
}

/// Ordered set of step ordinals used for partition cuts, exclusions, and crossing inputs.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepSet(pub BTreeSet<StepNumber>);

impl core::ops::Deref for StepSet {
    type Target = BTreeSet<StepNumber>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for StepSet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeSet<StepNumber>> for StepSet {
    fn from(value: BTreeSet<StepNumber>) -> Self {
        Self(value)
    }
}

impl From<StepSet> for BTreeSet<StepNumber> {
    fn from(value: StepSet) -> Self {
        value.0
    }
}

impl IntoIterator for StepSet {
    type Item = StepNumber;
    type IntoIter = std::collections::btree_set::IntoIter<StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a StepSet {
    type Item = &'a StepNumber;
    type IntoIter = std::collections::btree_set::Iter<'a, StepNumber>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl FromIterator<StepNumber> for StepSet {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = StepNumber>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<StepNumber> for StepSet {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = StepNumber>,
    {
        self.0.extend(iter);
    }
}

/// Per-step locality classifications indexed by step ordinal.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepLocalities(pub Vec<Locality>);

impl core::ops::Deref for StepLocalities {
    type Target = Vec<Locality>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for StepLocalities {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Locality>> for StepLocalities {
    fn from(value: Vec<Locality>) -> Self {
        Self(value)
    }
}

impl From<StepLocalities> for Vec<Locality> {
    fn from(value: StepLocalities) -> Self {
        value.0
    }
}

impl AsRef<[Locality]> for StepLocalities {
    fn as_ref(&self) -> &[Locality] {
        &self.0
    }
}

impl PartialEq<Vec<Locality>> for StepLocalities {
    fn eq(&self, other: &Vec<Locality>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[Locality; N]> for StepLocalities {
    fn eq(&self, other: &[Locality; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for StepLocalities {
    type Item = Locality;
    type IntoIter = std::vec::IntoIter<Locality>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a StepLocalities {
    type Item = &'a Locality;
    type IntoIter = std::slice::Iter<'a, Locality>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut StepLocalities {
    type Item = &'a mut Locality;
    type IntoIter = std::slice::IterMut<'a, Locality>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<Locality> for StepLocalities {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Locality>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<Locality> for StepLocalities {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = Locality>,
    {
        self.0.extend(iter);
    }
}

/// Top-level conjunct expressions flattened from a select condition.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlattenedCondition<'v>(pub Vec<&'v PlanExpression>);

impl<'v> core::ops::Deref for FlattenedCondition<'v> {
    type Target = Vec<&'v PlanExpression>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for FlattenedCondition<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'v> From<Vec<&'v PlanExpression>> for FlattenedCondition<'v> {
    fn from(value: Vec<&'v PlanExpression>) -> Self {
        Self(value)
    }
}

impl<'v> From<FlattenedCondition<'v>> for Vec<&'v PlanExpression> {
    fn from(value: FlattenedCondition<'v>) -> Self {
        value.0
    }
}

impl<'v> AsRef<[&'v PlanExpression]> for FlattenedCondition<'v> {
    fn as_ref(&self) -> &[&'v PlanExpression] {
        &self.0
    }
}

impl<'v> IntoIterator for FlattenedCondition<'v> {
    type Item = &'v PlanExpression;
    type IntoIter = std::vec::IntoIter<&'v PlanExpression>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'v, 'a> IntoIterator for &'a FlattenedCondition<'v> {
    type Item = &'a &'v PlanExpression;
    type IntoIter = std::slice::Iter<'a, &'v PlanExpression>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'v> FromIterator<&'v PlanExpression> for FlattenedCondition<'v> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = &'v PlanExpression>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<'v> Extend<&'v PlanExpression> for FlattenedCondition<'v> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = &'v PlanExpression>,
    {
        self.0.extend(iter);
    }
}

/// Per-step file-subject propagation results indexed by step ordinal.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubjectUses(pub Vec<SubjectUse>);

impl core::ops::Deref for SubjectUses {
    type Target = Vec<SubjectUse>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for SubjectUses {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<SubjectUse>> for SubjectUses {
    fn from(value: Vec<SubjectUse>) -> Self {
        Self(value)
    }
}

impl From<SubjectUses> for Vec<SubjectUse> {
    fn from(value: SubjectUses) -> Self {
        value.0
    }
}

impl AsRef<[SubjectUse]> for SubjectUses {
    fn as_ref(&self) -> &[SubjectUse] {
        &self.0
    }
}

impl PartialEq<Vec<SubjectUse>> for SubjectUses {
    fn eq(&self, other: &Vec<SubjectUse>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[SubjectUse; N]> for SubjectUses {
    fn eq(&self, other: &[SubjectUse; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for SubjectUses {
    type Item = SubjectUse;
    type IntoIter = std::vec::IntoIter<SubjectUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a SubjectUses {
    type Item = &'a SubjectUse;
    type IntoIter = std::slice::Iter<'a, SubjectUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut SubjectUses {
    type Item = &'a mut SubjectUse;
    type IntoIter = std::slice::IterMut<'a, SubjectUse>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<SubjectUse> for SubjectUses {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = SubjectUse>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<SubjectUse> for SubjectUses {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = SubjectUse>,
    {
        self.0.extend(iter);
    }
}
