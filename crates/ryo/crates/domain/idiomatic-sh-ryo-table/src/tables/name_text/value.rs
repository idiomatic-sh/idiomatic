//! The borrowed text of a name.

use crate::tables::constants::EMPTY_NAME;

/// The borrowed text of a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameText<'a>(&'a str);

impl<'a> From<&'a str> for NameText<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}

impl<'a> From<NameText<'a>> for &'a str {
    fn from(value: NameText<'a>) -> Self {
        value.0
    }
}

impl<'a> NameText<'a> {
    /// Constructs a name from a static UTF-8 byte literal.
    ///
    /// # Panics
    ///
    /// Panics if the bytes are invalid UTF-8.
    #[must_use]
    pub const fn literal<const N: usize>(bytes: &'a [u8; N]) -> Self {
        let (name, valid) = match str::from_utf8(bytes) {
            Ok(name) => (name, true),
            Err(_) => (EMPTY_NAME, false),
        };
        assert!(valid, "names must be UTF-8");
        Self(name)
    }
}
