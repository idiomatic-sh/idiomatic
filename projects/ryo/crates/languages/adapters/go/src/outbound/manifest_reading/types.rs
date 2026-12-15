//! Types shared across the `manifest_reading` port and its errors.
use std::fmt::{Display, Formatter, Result as FmtResult};

/// A 1-based line number in a Go manifest file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ManifestLine(pub(crate) usize);

impl Display for ManifestLine {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// The directive verb that opened or named a malformed manifest statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DirectiveVerb(pub(crate) Box<str>);

impl Display for DirectiveVerb {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}
