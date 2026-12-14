//! Shared parameter kinds paired with their Rust spellings.

use ryo_language::ParameterKind;

/// A method's receiver.
pub(crate) const RECEIVER: (ParameterKind, &str) = (ParameterKind::Receiver, "receiver");
/// An ordinary positional parameter.
pub(crate) const POSITIONAL: (ParameterKind, &str) = (ParameterKind::Positional, "positional");
/// C variadics have a Rust-specific spelling distinct from their shared kind.
pub(crate) const VARIADIC: (ParameterKind, &str) = (ParameterKind::VariadicPositional, "variadic");
