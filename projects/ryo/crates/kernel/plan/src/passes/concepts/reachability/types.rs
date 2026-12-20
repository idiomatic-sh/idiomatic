//! Data types for multiplicity blindness and semijoin source analysis.

use ryo_operators::steps::types::SourceOrdinal;
use ryo_operators::steps::types::StepNumber;

/// Memoization state for graph reachability predicates over steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worked {
    /// Not yet evaluated.
    Open,
    /// Predicate holds.
    Holds,
    /// Predicate does not hold.
    Fails,
}

/// Operand role name for multiplicity checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputRole {
    /// Primary `from` stream.
    From,
    /// `left` input of a binary operator.
    Left,
    /// `right` input of a binary operator.
    Right,
    /// Non-row-preserving or graph/metadata role.
    Other,
}

/// Whether a step processes each input row independently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowBehavior {
    /// Each `from` row passes through independently.
    RowWise,
    /// Multi-row, set, or graph operator.
    Other,
}

/// Whether a `group-count` counts distinct non-empty values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Distinctness {
    /// Counts distinct non-empty column values.
    Distinct,
    /// Counts every row or not a `group-count`.
    AllRows,
}

/// Whether consumers of a step can observe duplicate rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiplicityView {
    /// No consumer can observe duplicate rows.
    Blind,
    /// At least one consumer can observe duplicate rows.
    Observing,
}

/// Whether `kept_source` requires a cross-source join condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinTestPolicy {
    /// Require at least one conjunct reading both aliases.
    Required,
    /// Allow unconditional two-source selects.
    Optional,
}

/// Which source of a two-source select supplies all projected columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptSource {
    /// Source at position 0.
    First,
    /// Source at position 1.
    Second,
}

/// Planned probe mark computed before mutating `Steps`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProbePatch {
    /// Step to mark.
    pub step: StepNumber,
    /// Source ordinal to probe.
    pub probed: SourceOrdinal,
}

/// Eligible probe patches collected before mutating `Steps`.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbePatches(pub Vec<ProbePatch>);

impl core::ops::Deref for ProbePatches {
    type Target = Vec<ProbePatch>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for ProbePatches {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<ProbePatch>> for ProbePatches {
    fn from(value: Vec<ProbePatch>) -> Self {
        Self(value)
    }
}

impl From<ProbePatches> for Vec<ProbePatch> {
    fn from(value: ProbePatches) -> Self {
        value.0
    }
}

impl AsRef<[ProbePatch]> for ProbePatches {
    fn as_ref(&self) -> &[ProbePatch] {
        &self.0
    }
}

impl PartialEq<Vec<ProbePatch>> for ProbePatches {
    fn eq(&self, other: &Vec<ProbePatch>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[ProbePatch; N]> for ProbePatches {
    fn eq(&self, other: &[ProbePatch; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for ProbePatches {
    type Item = ProbePatch;
    type IntoIter = std::vec::IntoIter<ProbePatch>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ProbePatches {
    type Item = &'a ProbePatch;
    type IntoIter = std::slice::Iter<'a, ProbePatch>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut ProbePatches {
    type Item = &'a mut ProbePatch;
    type IntoIter = std::slice::IterMut<'a, ProbePatch>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<ProbePatch> for ProbePatches {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ProbePatch>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<ProbePatch> for ProbePatches {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = ProbePatch>,
    {
        self.0.extend(iter);
    }
}
