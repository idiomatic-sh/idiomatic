//! The types of the `embedded` port: plain data, public fields and derives, with no constructor and no inherent impl.

/// The text of a file that carries typescript among other text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Markup<'a>(pub &'a str);
