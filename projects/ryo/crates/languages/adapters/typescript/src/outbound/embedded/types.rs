//! The types of the `embedded` port: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::syntax::types::Stretch;
use core::ops::{Deref, DerefMut};

/// The text of a file that carries typescript among other text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Markup<'a>(pub &'a str);

/// Reusable buffer of non-overlapping embedded script byte ranges in file order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScriptStretches(pub Vec<Stretch>);

impl Deref for ScriptStretches {
    type Target = Vec<Stretch>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ScriptStretches {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[Stretch]> for ScriptStretches {
    fn as_ref(&self) -> &[Stretch] {
        &self.0
    }
}

impl From<Vec<Stretch>> for ScriptStretches {
    fn from(value: Vec<Stretch>) -> Self {
        Self(value)
    }
}
