//! Lexical source provenance, distinct from the runtime value of an expression.

use ryo_language::NameText;

/// A language version, compared by components rather than lexical text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Version {
    /// Major language version.
    pub major: PythonMajor,
    /// Minor language version.
    pub minor: PythonMinor,
}
/// One name in the standard builtin inventory and its first Python version.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Builtin {
    /// The canonical name in Python's builtin namespace.
    pub name: NameText<'static>,
    /// The first language version that supplies it.
    pub since: Version,
}
/// Python's major release number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PythonMajor(pub i64);

/// Python's minor release number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PythonMinor(pub i64);
