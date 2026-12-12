//! The names of the `bindings` concept: the word a pattern holds that is a variant of the prelude and not a binding.

/// `None`, as it is written in source.
pub(crate) const NONE: &[u8] = b"None";

/// The name the receiver is bound to.
pub(crate) const SELF_VALUE: &str = "self";
