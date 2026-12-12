//! Numeric values and worker-bound projection.

use ryo_language::{Flag, NameText};

/// A numeric literal: its kind and whether the digits written survive the value it stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NumberFacts {
    /// `integer` or `float`.
    pub kind: NameText<'static>,
    /// Whether the written digits are the value's: always for an integer.
    pub exact: Flag,
}

/// Writes one batch with the worker's instruments.
#[derive(Debug)]
pub(crate) struct NumericLiteralWriter<'i, I> {
    /// Kit selected when linking the provider.
    pub(crate) instruments: &'i I,
}
