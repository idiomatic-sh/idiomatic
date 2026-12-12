//! Names and bindings read from TypeScript syntax.

use ryo_language::Position;

/// The exact spelling of one syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenSpelling<'a>(pub &'a str);

/// Whether an occurrence is a reference use or a binding/key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameReference {
    /// The name is read where it occurs: a reference.
    Use,
    /// The name is declared or used as a key where it occurs.
    Binding,
}

/// A binding and the string literal assigned to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Assignment {
    /// The name being bound.
    pub binding: Position,
    /// The string literal it is bound to.
    pub value: Position,
}

/// File writer sharing one borrowed worker kit.
#[derive(Debug)]
pub(crate) struct NameWriter<'i, I> {
    /// Instruments selected when linking the provider.
    pub(crate) instruments: &'i I,
}
