//! Early-exit decisions for bound operator nodes.

use crate::compare::types::Scalar;
use ryo_symbols::lookup::types::TextLookup;

/// Facts that may establish emptiness without demanding a source.
#[derive(Clone, Copy, Debug)]
pub enum FactPredicate<'a> {
    /// Inspect only the row count of the filled relation.
    Base,
    /// Test a prepared condition using the dictionary lookup of the empty spelling.
    Select(&'a Scalar, TextLookup),
}

/// What the worker should do after the early-empty check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StopAnswer {
    /// Evaluate the node normally.
    Proceed,
    /// The node is known to have no rows in this file.
    Empty,
}
