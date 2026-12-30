//! Transparent representation conversions for query token types.
use super::{ByteOffset, QueryText, QueryView, WordText};

impl<'a> From<&'a str> for QueryView<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}

impl<'a> From<QueryView<'a>> for &'a str {
    fn from(value: QueryView<'a>) -> Self {
        value.0
    }
}

impl AsRef<str> for QueryText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for WordText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<usize> for ByteOffset {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<ByteOffset> for usize {
    fn from(value: ByteOffset) -> Self {
        value.0
    }
}
