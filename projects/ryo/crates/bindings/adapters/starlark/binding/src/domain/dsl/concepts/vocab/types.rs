//! Pure data contracts for Starlark attribute vocabulary resolution.

use ryo::query::select::Property;

/// Position-only span boundary attribute exposed on `Selector` and `Branch` handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BoundProp {
    /// Byte offset of the start of the line containing the capture's start.
    LineStart,
    /// Byte offset immediately following the line terminator after the capture's end.
    NextLine,
}

/// Property resolved from attribute access (`var.<attr>`) on a `Selector` or `Branch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AttrProp {
    /// Standard or provider-defined [`Property`].
    Fact(Property),
    /// Line-boundary span endpoint usable in `.span(start, end)`.
    Bound(BoundProp),
}

/// Closed control-flow occurrence mode parsed from `path_count(test, selectors)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StarFlowOccurrence {
    /// No path establishes the witness or a normal path misses it (`"missing"`).
    Missing,
    /// One path can observe the witness more than once (`"repeated"`).
    Repeated,
    /// At least one witness is reachable (`"present"`).
    Present,
    /// No matching witness is reachable (`"absent"`).
    Absent,
}

/// Compile-time scalar domain of a `SyntaxProperty`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScalarDomainKind {
    /// Text-domain property.
    Text,
    /// Numeric-domain property.
    Number,
    /// Expression-identity property.
    Expression,
}

/// Explicit lookup outcome avoiding `Option` on internal vocabulary helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VocabLookup<T> {
    /// Name matched a closed vocabulary variant.
    Found(T),
    /// Name was not recognized in the closed vocabulary.
    Unknown,
}
