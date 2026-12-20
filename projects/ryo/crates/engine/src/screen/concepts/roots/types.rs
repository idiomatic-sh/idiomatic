//! Inputs of the root compiler.
use core::ops::{Deref, DerefMut};
use rustc_hash::FxHashSet;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;

/// One admitted binding prepared for witness compilation.
#[derive(Clone, Copy, Debug)]
pub struct AdmittedBinding {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
}

/// Bindings whose compiled witness roots require interned per-file position words.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordInternBindings(pub FxHashSet<BindingNumber>);

impl Deref for WordInternBindings {
    type Target = FxHashSet<BindingNumber>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for WordInternBindings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashSet<BindingNumber>> for WordInternBindings {
    fn from(value: FxHashSet<BindingNumber>) -> Self {
        Self(value)
    }
}

impl FromIterator<BindingNumber> for WordInternBindings {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = BindingNumber>,
    {
        Self(iter.into_iter().collect())
    }
}
