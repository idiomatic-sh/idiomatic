//! Plain data types for deduplicated call arguments.
use ryo_ryoql::query_syntax::types::Argument;

/// Deduplicated call arguments in first-name order, keeping each name's last value.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeduplicatedArgs<'a>(pub Vec<&'a Argument>);

impl<'a> core::ops::Deref for DeduplicatedArgs<'a> {
    type Target = Vec<&'a Argument>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for DeduplicatedArgs<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> From<Vec<&'a Argument>> for DeduplicatedArgs<'a> {
    fn from(value: Vec<&'a Argument>) -> Self {
        Self(value)
    }
}

impl<'a> From<DeduplicatedArgs<'a>> for Vec<&'a Argument> {
    fn from(value: DeduplicatedArgs<'a>) -> Self {
        value.0
    }
}

impl<'a> AsRef<[&'a Argument]> for DeduplicatedArgs<'a> {
    fn as_ref(&self) -> &[&'a Argument] {
        &self.0
    }
}

impl<'a> PartialEq<Vec<&'a Argument>> for DeduplicatedArgs<'a> {
    fn eq(&self, other: &Vec<&'a Argument>) -> bool {
        self.0 == *other
    }
}

impl<'a, const N: usize> PartialEq<[&'a Argument; N]> for DeduplicatedArgs<'a> {
    fn eq(&self, other: &[&'a Argument; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl<'a> IntoIterator for DeduplicatedArgs<'a> {
    type Item = &'a Argument;
    type IntoIter = std::vec::IntoIter<&'a Argument>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, 'b> IntoIterator for &'b DeduplicatedArgs<'a> {
    type Item = &'b &'a Argument;
    type IntoIter = std::slice::Iter<'b, &'a Argument>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> FromIterator<&'a Argument> for DeduplicatedArgs<'a> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = &'a Argument>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<'a> Extend<&'a Argument> for DeduplicatedArgs<'a> {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = &'a Argument>,
    {
        self.0.extend(iter);
    }
}
