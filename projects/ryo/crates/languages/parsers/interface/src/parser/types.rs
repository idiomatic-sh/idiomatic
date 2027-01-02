//! Passive session binding context for `ParserServicePort` adapters.

/// Borrowed session context pairing reusable worker storage with an injected flat-tree validator.
#[derive(Debug)]
pub struct SessionContext<'a, S, V> {
    /// Caller-owned reusable worker-local parser and AST scratch storage.
    pub storage: &'a mut S,
    /// Injected flat-tree and auxiliary-span invariant validator.
    pub validator: &'a V,
}
