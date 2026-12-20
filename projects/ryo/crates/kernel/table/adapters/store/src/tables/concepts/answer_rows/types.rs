//! Packed answer rows reported for one rule in one file.

use ryo_table::table::types::AnswerLocation;
use ryo_table::table::types::CellWord;

/// One kept answer row with its typed cells and separate source location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedAnswer {
    /// Typed cell words adopted directly from the caller.
    pub words: Box<[CellWord]>,
    /// Line and column location reported beside the row.
    pub location: AnswerLocation,
}

/// Ordered buffer of located answers accumulated before sealing.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocatedAnswers(pub Vec<LocatedAnswer>);

impl core::ops::Deref for LocatedAnswers {
    type Target = Vec<LocatedAnswer>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for LocatedAnswers {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<LocatedAnswer>> for LocatedAnswers {
    fn from(value: Vec<LocatedAnswer>) -> Self {
        Self(value)
    }
}

impl From<LocatedAnswers> for Vec<LocatedAnswer> {
    fn from(value: LocatedAnswers) -> Self {
        value.0
    }
}

impl PartialEq<[LocatedAnswer]> for LocatedAnswers {
    fn eq(&self, other: &[LocatedAnswer]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[LocatedAnswer; N]> for LocatedAnswers {
    fn eq(&self, other: &[LocatedAnswer; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
