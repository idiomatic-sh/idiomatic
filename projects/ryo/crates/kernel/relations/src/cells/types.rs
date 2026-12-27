//! Scalar cell value types and conversions.

use core::fmt::{Display, Formatter, Result as FmtResult};

/// A two-state flag carried as a typed value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Flag {
    /// Lowered.
    Lowered,
    /// Raised.
    Raised,
}

impl Display for Flag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&matches!(self, Self::Raised), f)
    }
}

/// A signed 64-bit integer value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Integer(i64);

impl From<i64> for Integer {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<Integer> for i64 {
    fn from(value: Integer) -> Self {
        value.0
    }
}

impl Display for Integer {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&i64::from(*self), f)
    }
}
