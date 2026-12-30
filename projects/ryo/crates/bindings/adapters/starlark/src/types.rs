//! Passive domain newtypes used across Starlark module planning and wire-dict decoding.

use ryo_bindings::BindingModulePath;
use starlark::syntax::AstModule;
use starlark::values::Value;

/// Static dict key name read from prelude-constructed Starlark dictionaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DictKey(pub(crate) &'static str);

/// `_t` discriminator tag identifying a prelude-constructed Starlark dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireTag<'a>(pub(crate) &'a str);

/// Static diagnostic label identifying the schema construct currently being decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContextLabel(pub(crate) &'static str);

/// Borrowed UTF-8 text unpacked from a Starlark heap string value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WireText<'v>(pub(crate) &'v str);

/// Non-negative count of child items or tuple elements tracked by iterative decoders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StarlarkItemCount(pub(crate) usize);

/// Zero-based index identifying one parsed library module during topological ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LibIndex(pub(crate) usize);

/// Explicit presence wrapper replacing `Option<Value>` across Starlark dict readers.
pub(crate) enum OptionalValue<'v> {
    /// Key was omitted or bound to Starlark `None`.
    Absent,
    /// Key was present and non-`None`.
    Present(Value<'v>),
}

/// Parsed Starlark library module paired with its resolved library dependency indices.
pub(crate) struct ParsedLibrary {
    /// Logical repository-relative module path.
    pub(crate) path: BindingModulePath,
    /// Parsed Starlark AST ready for evaluation.
    pub(crate) ast: AstModule,
    /// Indices of library modules loaded by this library.
    pub(crate) deps: Vec<LibIndex>,
}

/// Topologically ordered Starlark library evaluation plan.
pub(crate) struct PlannedLibraries {
    /// Parsed library modules indexed by `LibIndex`.
    pub(crate) parsed: Vec<ParsedLibrary>,
    /// Topological evaluation order (dependencies before dependents).
    pub(crate) order: Vec<LibIndex>,
}
