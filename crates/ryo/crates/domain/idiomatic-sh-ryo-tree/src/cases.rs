//! Value expectations for the ten original tree observations.
use std::fmt::{Debug, Display};

/// The tree's observations are successful reads of a completed parser walk.
pub(crate) enum Word {
    /// Compare the complete observed row with its recorded result.
    Succeeds,
}

/// Independent observation extracted from the reference suite.
pub(crate) enum Expect<Value> {
    /// The exact value the reference returned.
    Value(Value),
}

/// Check a named row without losing the field values in a failed assertion.
pub(crate) fn run<Value>(
    name: impl Display,
    Word::Succeeds: Word,
    Expect::Value(value): Expect<Value>,
    actual: &Value,
) where
    Value: Debug + PartialEq,
{
    assert_eq!(actual, &value, "{name}");
}
