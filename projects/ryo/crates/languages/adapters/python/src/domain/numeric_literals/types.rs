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

/// Outcome of decoding a scalar integer or float literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParsedNumber {
    /// The node is an integer or float literal.
    Number(NumberFacts),
    /// The node is a complex literal or not a numeric literal.
    NotScalarNumber,
}

impl From<Option<NumberFacts>> for ParsedNumber {
    fn from(value: Option<NumberFacts>) -> Self {
        match value {
            Some(facts) => Self::Number(facts),
            None => Self::NotScalarNumber,
        }
    }
}

impl From<ParsedNumber> for Option<NumberFacts> {
    fn from(value: ParsedNumber) -> Self {
        match value {
            ParsedNumber::Number(facts) => Some(facts),
            ParsedNumber::NotScalarNumber => None,
        }
    }
}
