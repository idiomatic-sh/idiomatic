//! Source ordinals and regex compiler diagnostics.
/// A source's place among an operator's ordered inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceOrdinal(usize);
impl From<usize> for SourceOrdinal {
    fn from(value: usize) -> Self {
        Self(value)
    }
}
impl From<SourceOrdinal> for usize {
    fn from(value: SourceOrdinal) -> Self {
        value.0
    }
}

/// Pattern compiler diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexReason(String);
impl From<String> for RegexReason {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<RegexReason> for String {
    fn from(value: RegexReason) -> Self {
        value.0
    }
}
impl AsRef<str> for RegexReason {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
