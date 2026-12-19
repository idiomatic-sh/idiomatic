//! The types of the `bindings` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::DeclarationKind;
use ryo_language::Position;
use ryo_language::Symbol;

/// One name a declaration binds: the `defines` row it gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    /// The declaration: a parameter, or the node that declares the name.
    pub id: Position,
    /// The binding identifier that names it.
    pub binding: Position,
    /// The scope the name binds in.
    pub owner: Position,
    /// What kind of declaration it is.
    pub kind: DeclarationKind,
}

/// Semantic resolution state of a single identifier reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingState {
    /// Resolves to a single declaration in this file.
    UniqueDeclaration,
    /// Resolves to multiple declarations of the same name in this file.
    AlternativeDeclarations,
    /// Unresolved reference naming a built-in global.
    Builtin,
    /// Unresolved reference naming no known declaration or global.
    Unbound,
}

/// Whether a resolved reference targets one declaration or multiple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingCertainty {
    /// Exactly one candidate declaration.
    Unique,
    /// More than one candidate declaration.
    Alternative,
}

/// Lazily interned constant symbol slot scoped to one file fill pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CachedSymbol {
    /// Not yet interned in this pass.
    #[default]
    Uninterned,
    /// Already interned into the active dictionary.
    Interned(Symbol),
}

/// Per-file cache of constant binding context, state, and certainty symbols so each fixed word
/// is interned at most once per file instead of once per emitted row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BindingWordCache {
    /// Cached `"value"` symbol.
    pub value: CachedSymbol,
    /// Cached `"type"` symbol.
    pub r#type: CachedSymbol,
    /// Cached `"write"` symbol.
    pub write: CachedSymbol,
    /// Cached `"read-write"` symbol.
    pub read_write: CachedSymbol,
    /// Cached `"unique-declaration"` symbol.
    pub unique_declaration: CachedSymbol,
    /// Cached `"alternative-declarations"` symbol.
    pub alternative_declarations: CachedSymbol,
    /// Cached `"builtin"` symbol.
    pub builtin: CachedSymbol,
    /// Cached `"unbound"` symbol.
    pub unbound: CachedSymbol,
    /// Cached `"unique"` symbol.
    pub unique: CachedSymbol,
    /// Cached `"alternative"` symbol.
    pub alternative: CachedSymbol,
}
