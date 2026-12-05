//! The static name a service assigns to a measurement point.

use crate::instruments::constants::EMPTY_NAME;

/// The static name a service assigns to a measurement point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointName(&'static str);

impl From<&'static str> for PointName {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}

impl From<PointName> for &'static str {
    fn from(value: PointName) -> Self {
        value.0
    }
}

impl PointName {
    /// Constructs a name from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if the bytes are invalid UTF-8.
    #[must_use]
    pub const fn literal<const N: usize>(bytes: &'static [u8; N]) -> Self {
        let (name, valid) = match str::from_utf8(bytes) {
            Ok(name) => (name, true),
            Err(_) => (EMPTY_NAME, false),
        };
        assert!(valid, "measurement names must be UTF-8");
        Self(name)
    }
}
