//! Data contracts for prepared scalar cells and borrowed spellings.
use crate::compare::types::PredicateOutcome;
use ryo_table::{CellKind, CellWord};
use std::borrow::Cow;

/// A typed word read from a row or produced by a scalar call.
#[derive(Clone, Copy)]
pub(crate) struct ScalarCell(pub CellKind, pub CellWord);

/// The spelling of a rendered cell; dictionary and path bytes are borrowed whenever possible.
pub(crate) struct WordSpelling<'a>(pub Cow<'a, [u8]>);

impl From<bool> for ScalarCell {
    fn from(value: bool) -> Self {
        Self(CellKind::Flag, u64::from(value).into())
    }
}

impl From<PredicateOutcome> for ScalarCell {
    fn from(value: PredicateOutcome) -> Self {
        Self::from(value == PredicateOutcome::Holds)
    }
}
