//! The types of the `validation` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::check::types::BoundObservationInput;
use crate::check::types::NamedRelationSchema;
use crate::check::types::PlanParameter;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::StepName;
use ryo_relations::description::types::HostedRelation;

/// What a program's checks need to know about its inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known<'a> {
    /// Whether step references must already carry linker-assigned identities.
    pub linking: Linking,
    /// The names of the steps defined so far.
    pub steps: Vec<&'a StepName>,
    /// Caller-declared typed sources.
    pub named: &'a [NamedRelationSchema],
    /// Whole-root span for conflicting caller-provided declarations.
    pub span: QuerySpan,
    /// Language-provided sources, in caller order.
    pub hosted: &'a [HostedRelation],
    /// Exact typed external sources declared by this compilation request, not host tables.
    pub observations: &'a [BoundObservationInput],
}

/// Whether a relation name was already resolved by named, hosted, or observation declarations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeclaredRelationStatus {
    /// Found among named schemas, hosted relations, or bound observation inputs.
    Declared,
    /// Must be looked up in the built-in catalog.
    NeedsCatalog,
}

/// Resolved plan parameters validated against a linked program.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanParameters(pub Vec<PlanParameter>);

impl core::ops::Deref for PlanParameters {
    type Target = Vec<PlanParameter>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PlanParameters {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<PlanParameter>> for PlanParameters {
    fn from(value: Vec<PlanParameter>) -> Self {
        Self(value)
    }
}

impl From<PlanParameters> for Vec<PlanParameter> {
    fn from(value: PlanParameters) -> Self {
        value.0
    }
}

impl AsRef<[PlanParameter]> for PlanParameters {
    fn as_ref(&self) -> &[PlanParameter] {
        &self.0
    }
}

impl PartialEq<Vec<PlanParameter>> for PlanParameters {
    fn eq(&self, other: &Vec<PlanParameter>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[PlanParameter; N]> for PlanParameters {
    fn eq(&self, other: &[PlanParameter; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for PlanParameters {
    type Item = PlanParameter;
    type IntoIter = std::vec::IntoIter<PlanParameter>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PlanParameters {
    type Item = &'a PlanParameter;
    type IntoIter = std::slice::Iter<'a, PlanParameter>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut PlanParameters {
    type Item = &'a mut PlanParameter;
    type IntoIter = std::slice::IterMut<'a, PlanParameter>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<PlanParameter> for PlanParameters {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = PlanParameter>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<PlanParameter> for PlanParameters {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = PlanParameter>,
    {
        self.0.extend(iter);
    }
}
