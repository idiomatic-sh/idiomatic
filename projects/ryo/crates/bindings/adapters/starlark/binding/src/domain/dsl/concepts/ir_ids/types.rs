//! Leaf newtype contracts with zero internal module dependencies.

mod conversions;

/// Borrowed DSL attribute, keyword, or vocabulary identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StarAttr<'a>(pub(crate) &'a str);

/// Owned UTF-8 text unpacked from a call argument.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StarText(pub(crate) Box<str>);

/// Signed 64-bit integer unpacked from a call argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct StarInt(pub(crate) i64);

/// Zero-based positional argument slot index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ArgIndex(pub(crate) usize);

/// Node, condition, or field budget counter enforced during DSL construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TickCount(pub(crate) usize);

/// Nesting depth counter tracked during expression and series construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ArenaDepth(pub(crate) usize);
