//! Data types for backward node-origin tracing.

use crate::partition::types::NodeDemand;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;

/// Bounded recursion depth when tracing a node column's file-local origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OriginDepth(pub u32);

/// Active `(step, column)` entry tracked on the recursion stack to prevent cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OriginKey {
    /// Step currently being traced.
    pub step: StepNumber,
    /// Column ordinal currently being traced.
    pub column: ColumnNumber,
}

/// Hierarchical orientation of a tree axis direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisOrientation {
    /// Walks upward toward ancestors or parents.
    Ancestor,
    /// Walks downward toward descendants or children.
    Descendant,
}

/// Collection of [`NodeDemand`] parts to be deduplicated and unioned.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeDemands(pub Vec<NodeDemand>);

impl core::ops::Deref for NodeDemands {
    type Target = Vec<NodeDemand>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for NodeDemands {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<NodeDemand>> for NodeDemands {
    fn from(value: Vec<NodeDemand>) -> Self {
        Self(value)
    }
}

impl From<NodeDemands> for Vec<NodeDemand> {
    fn from(value: NodeDemands) -> Self {
        value.0
    }
}

impl AsRef<[NodeDemand]> for NodeDemands {
    fn as_ref(&self) -> &[NodeDemand] {
        &self.0
    }
}

impl PartialEq<Vec<NodeDemand>> for NodeDemands {
    fn eq(&self, other: &Vec<NodeDemand>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[NodeDemand; N]> for NodeDemands {
    fn eq(&self, other: &[NodeDemand; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for NodeDemands {
    type Item = NodeDemand;
    type IntoIter = std::vec::IntoIter<NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a NodeDemands {
    type Item = &'a NodeDemand;
    type IntoIter = std::slice::Iter<'a, NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut NodeDemands {
    type Item = &'a mut NodeDemand;
    type IntoIter = std::slice::IterMut<'a, NodeDemand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<NodeDemand> for NodeDemands {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = NodeDemand>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<NodeDemand> for NodeDemands {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = NodeDemand>,
    {
        self.0.extend(iter);
    }
}
