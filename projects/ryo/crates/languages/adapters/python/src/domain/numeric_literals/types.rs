//! Numeric values and worker-bound projection.

use ryo_language::Flag;
use ryo_language::NameText;

/// A numeric literal: its kind and whether the digits written survive the value it stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NumberFacts {
    /// `integer` or `float`.
    pub kind: NameText<'static>,
    /// Whether the written digits are the value's: always for an integer.
    pub exact: Flag,
}
