//! Closed method-table lookup outcome for `ValueDispatchView`.

/// Result of looking up a method name on a native DSL handle.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MethodLookup<T> {
    /// Method name matched a known method on this value kind.
    Found(T),
    /// Name is not a method on this value kind.
    Missing,
}
