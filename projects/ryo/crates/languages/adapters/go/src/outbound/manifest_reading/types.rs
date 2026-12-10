//! Types shared across the `manifest_reading` port and its errors.

/// A 1-based line number in a Go manifest file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ManifestLine(pub(crate) usize);

impl std::fmt::Display for ManifestLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The directive verb that opened or named a malformed manifest statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DirectiveVerb(pub(crate) Box<str>);

impl std::fmt::Display for DirectiveVerb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
