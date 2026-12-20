//! Plain data types for fragment statement lowering.
use ryo_operators::compare::types::PlanConstant;

/// Lowered parameter values for a fragment invocation in declaration order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FragmentParameters(pub Vec<PlanConstant>);

impl core::ops::Deref for FragmentParameters {
    type Target = Vec<PlanConstant>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for FragmentParameters {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PlanConstant>> for FragmentParameters {
    fn from(value: Vec<PlanConstant>) -> Self {
        Self(value)
    }
}

impl From<FragmentParameters> for Vec<PlanConstant> {
    fn from(value: FragmentParameters) -> Self {
        value.0
    }
}

impl AsRef<[PlanConstant]> for FragmentParameters {
    fn as_ref(&self) -> &[PlanConstant] {
        &self.0
    }
}

impl PartialEq<Vec<PlanConstant>> for FragmentParameters {
    fn eq(&self, other: &Vec<PlanConstant>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[PlanConstant; N]> for FragmentParameters {
    fn eq(&self, other: &[PlanConstant; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for FragmentParameters {
    type Item = PlanConstant;
    type IntoIter = std::vec::IntoIter<PlanConstant>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a FragmentParameters {
    type Item = &'a PlanConstant;
    type IntoIter = std::slice::Iter<'a, PlanConstant>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut FragmentParameters {
    type Item = &'a mut PlanConstant;
    type IntoIter = std::slice::IterMut<'a, PlanConstant>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<PlanConstant> for FragmentParameters {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PlanConstant>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PlanConstant> for FragmentParameters {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PlanConstant>,
    {
        self.0.extend(iter);
    }
}
