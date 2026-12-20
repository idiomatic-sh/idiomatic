//! Data types for expression and column-mention walks across marking passes.

use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::steps::types::StepNumber;

/// Number of steps marked by one pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkCount(pub usize);

/// Borrowed column name inspected during pass analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnTarget<'a>(pub &'a str);

/// Whether an expression or step mentions the inspected column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mention {
    /// The column is mentioned.
    Found,
    /// The column is not mentioned.
    Absent,
}

/// Alias under which an expression reads a column during pass analysis.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReadAlias {
    /// Unqualified column read.
    Unaliased,
    /// Qualified alias name.
    Named(AliasName),
    /// Constant appearing in an alias slot of a legacy list constant.
    Other(PlanConstant),
}

/// Planned scalar pushdown computed before mutating `Steps`.
pub(super) struct PushdownPatch {
    /// Join step to mark.
    pub step: StepNumber,
    /// Necessary condition pushed down from its sole consumer.
    pub condition: PlanExpression,
}

/// Whether an expression is total (cannot fail with a runtime call or dynamic error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PushdownTotality {
    /// Total scalar expression.
    Total,
    /// Contains a function call or non-scalar literal that may fail or require dynamic dispatch.
    Fallible,
}

/// Flattened left-to-right conjunct expressions of an `and` tree.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conjuncts<'e>(pub Vec<&'e PlanExpression>);

impl<'e> core::ops::Deref for Conjuncts<'e> {
    type Target = Vec<&'e PlanExpression>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for Conjuncts<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'e> From<Vec<&'e PlanExpression>> for Conjuncts<'e> {
    fn from(value: Vec<&'e PlanExpression>) -> Self {
        Self(value)
    }
}

impl<'e> From<Conjuncts<'e>> for Vec<&'e PlanExpression> {
    fn from(value: Conjuncts<'e>) -> Self {
        value.0
    }
}

impl<'e> AsRef<[&'e PlanExpression]> for Conjuncts<'e> {
    fn as_ref(&self) -> &[&'e PlanExpression] {
        &self.0
    }
}

impl<'e> PartialEq<Vec<&'e PlanExpression>> for Conjuncts<'e> {
    fn eq(&self, other: &Vec<&'e PlanExpression>) -> bool {
        self.0 == *other
    }
}

impl<'e, const N: usize> PartialEq<[&'e PlanExpression; N]> for Conjuncts<'e> {
    fn eq(&self, other: &[&'e PlanExpression; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl<'e> IntoIterator for Conjuncts<'e> {
    type Item = &'e PlanExpression;
    type IntoIter = std::vec::IntoIter<&'e PlanExpression>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'e, 'a> IntoIterator for &'a Conjuncts<'e> {
    type Item = &'a &'e PlanExpression;
    type IntoIter = std::slice::Iter<'a, &'e PlanExpression>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'e> FromIterator<&'e PlanExpression> for Conjuncts<'e> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = &'e PlanExpression>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<'e> Extend<&'e PlanExpression> for Conjuncts<'e> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = &'e PlanExpression>,
    {
        self.0.extend(iter);
    }
}
