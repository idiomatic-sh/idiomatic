//! Inputs of the root compiler.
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
