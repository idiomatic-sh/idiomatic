//! Plain data types for source-match capture bindings.
use ryo_operators::operands::types::CapturedText;

/// Ordered capture group to output column bindings.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapturedTexts(pub Vec<CapturedText>);

impl core::ops::Deref for CapturedTexts {
    type Target = Vec<CapturedText>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for CapturedTexts {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<CapturedText>> for CapturedTexts {
    fn from(value: Vec<CapturedText>) -> Self {
        Self(value)
    }
}

impl From<CapturedTexts> for Vec<CapturedText> {
    fn from(value: CapturedTexts) -> Self {
        value.0
    }
}

impl AsRef<[CapturedText]> for CapturedTexts {
    fn as_ref(&self) -> &[CapturedText] {
        &self.0
    }
}

impl PartialEq<Vec<CapturedText>> for CapturedTexts {
    fn eq(&self, other: &Vec<CapturedText>) -> bool {
        self.0 == *other
    }
}

impl<const N: usize> PartialEq<[CapturedText; N]> for CapturedTexts {
    fn eq(&self, other: &[CapturedText; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl IntoIterator for CapturedTexts {
    type Item = CapturedText;
    type IntoIter = std::vec::IntoIter<CapturedText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CapturedTexts {
    type Item = &'a CapturedText;
    type IntoIter = std::slice::Iter<'a, CapturedText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut CapturedTexts {
    type Item = &'a mut CapturedText;
    type IntoIter = std::slice::IterMut<'a, CapturedText>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<CapturedText> for CapturedTexts {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = CapturedText>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<CapturedText> for CapturedTexts {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = CapturedText>,
    {
        self.0.extend(iter);
    }
}
