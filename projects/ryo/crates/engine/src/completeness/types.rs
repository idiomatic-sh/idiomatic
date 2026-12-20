//! Types identifying incomplete inputs and their uncertainty scope.
use crate::scan::types::PartialRead;
use core::ops::{Deref, DerefMut};
use ryo_operators::steps::types::PlanNodeId;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;

/// Ordered partial-read evidence accumulated for one rule evaluation.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RulePartials(pub Vec<PartialRead>);

impl Deref for RulePartials {
    type Target = Vec<PartialRead>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RulePartials {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[PartialRead]> for RulePartials {
    fn as_ref(&self) -> &[PartialRead] {
        &self.0
    }
}

impl From<Vec<PartialRead>> for RulePartials {
    fn from(value: Vec<PartialRead>) -> Self {
        Self(value)
    }
}

impl From<RulePartials> for Vec<PartialRead> {
    fn from(value: RulePartials) -> Self {
        value.0
    }
}

impl FromIterator<PartialRead> for RulePartials {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PartialRead>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PartialRead> for RulePartials {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PartialRead>,
    {
        self.0.extend(iter);
    }
}

impl IntoIterator for RulePartials {
    type Item = PartialRead;
    type IntoIter = std::vec::IntoIter<PartialRead>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a RulePartials {
    type Item = &'a PartialRead;
    type IntoIter = core::slice::Iter<'a, PartialRead>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut RulePartials {
    type Item = &'a mut PartialRead;
    type IntoIter = core::slice::IterMut<'a, PartialRead>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl PartialEq<Vec<PartialRead>> for RulePartials {
    fn eq(&self, other: &Vec<PartialRead>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[PartialRead]> for RulePartials {
    fn eq(&self, other: &[PartialRead]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[PartialRead; N]> for RulePartials {
    fn eq(&self, other: &[PartialRead; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

/// One plan input node whose rows were read only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IncompleteRead {
    /// Plan node carrying the incomplete input.
    pub input: PlanNodeId,
    /// Scope of rows that may be missing from this input.
    pub scope: IncompleteScope,
}

/// Scope of uncertainty attached to an [`IncompleteRead`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IncompleteScope {
    /// Missing rows may affect any file across the repository.
    Repository,
    /// Missing rows are confined to one specific file.
    File(FileId),
}

/// Selected execution graph and absence rules for one evaluation worker.
#[derive(Debug)]
pub struct CompletenessParts<R, P, Op> {
    /// Bound operator graph used across normal and restricted steps.
    pub runner: R,
    /// Operator vocabulary for lookup in the worker and its readiness checks.
    pub operators: Op,
    /// Selected rule for incomplete negative, grouping and ordering inputs.
    pub classifier: P,
}

/// Measurements belonging to the shared classifier.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CompletenessPoint {
    /// Determine how a step depends on incomplete inputs.
    Sensitivity,
}

/// One named partial borrowed while computing coverage.
#[derive(Clone, Copy, Debug)]
pub struct NamedPartial<'a> {
    /// Name selected by a provider.
    pub relation: &'a RelationName,
    /// The affected input read.
    pub partial: &'a PartialRead,
}
