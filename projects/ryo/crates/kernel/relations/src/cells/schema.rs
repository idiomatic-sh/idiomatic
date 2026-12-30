//! Display formatting contracts for scalar cell values.

use super::types::{Flag, Integer};
use core::fmt::{Display, Formatter, Result as FmtResult};

/// Unpacked integer representation formatted by [`Integer`]'s [`Display`] implementation.
struct FormattedInteger(i64);

impl From<Integer> for FormattedInteger {
    fn from(value: Integer) -> Self {
        Self(i64::from(value))
    }
}

impl Display for Flag {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&matches!(self, Self::Raised), f)
    }
}

impl Display for Integer {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&FormattedInteger::from(*self).0, f)
    }
}
