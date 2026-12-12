//! The types of the `references` concept: plain data, public fields and derives, with no constructor and no inherent impl.

/// What a call calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Called {
    /// The element that writes the callee: the path of a call, the name of a method call.
    pub callee: ryo_language::Position,
    /// The name it is called by.
    pub target: ryo_language::Symbol,
}

/// Whether a path writes exactly one name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Singleness {
    /// It writes one.
    Single,
    /// It writes none, or several.
    Several,
}

/// Whether a path is a use of a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Usage {
    /// The outermost path of a use of a name.
    Written,
    /// Part of a longer path, or the path of a `use`.
    Skipped,
}

/// Streams one requested relation using the worker's instrumentation.
#[derive(Debug)]
pub(crate) struct ReferenceWriter<'i, I> {
    /// Kit selected at the composition root.
    pub(crate) instruments: &'i I,
}
