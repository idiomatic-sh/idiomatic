//! The text the `oxc_parser` adapter reads with.

use ryo_language::NameRef;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::Spelling;

/// Catalog columns whose identifier spellings come strictly from `Node::Identifier` tokens and
/// therefore appear verbatim in TypeScript's raw token words (aside from `\u{...}` unicode-escape
/// identifiers, which the engine's generic `FactColumn` escape-hatch bypasses).
///
/// Columns that can also emit `PrivateIdentifier` (`#name` -> `"name"`) or `Literal` (`"name"` ->
/// `"name"`) — namely `defines.name`, `function.name`, `static-call.target`, `reference.target`,
/// `decorates.target`, `inherits.target`, `string-literal.value`, and `static-import.target` —
/// are intentionally excluded because `FileColumns` preserves raw source text on token spans.
pub(super) const TYPESCRIPT_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef::literal("parameter"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("binding-read"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("resolves"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("binding"),
        spelling: Spelling::Whole,
    },
];

/// What the adapter says of bytes that are not UTF-8.
pub(super) const NOT_UTF8: &str =
    "invalid UTF-8: the language reads a file as UTF-8 text, and the parser reads it no further";

/// The two words of `import.meta`: the meta and the property TypeScript-ESTree gives a `MetaProperty` as identifiers.
pub(super) const IMPORT_META: [&str; 2] = ["import", "meta"];
/// The two words of `new.target`, likewise.
pub(super) const NEW_TARGET: [&str; 2] = ["new", "target"];

/// TypeScript retains this import-options key as a keyword token.
pub(super) const IMPORT_OPTIONS_KEY: &str = "with";

/// The extension Oxc reads plain TypeScript by.
pub(super) const PLAIN_EXTENSION: &str = "ts";
/// The extension Oxc reads TypeScript with JSX by.
pub(super) const JSX_EXTENSION: &str = "tsx";
/// The extension Oxc reads TypeScript that is always a module by.
pub(super) const MODULE_EXTENSION: &str = "mts";
/// The extension Oxc reads TypeScript that is always `CommonJS` by.
pub(super) const COMMONJS_EXTENSION: &str = "cts";
/// The extension Oxc reads plain JavaScript by.
pub(super) const SCRIPT_EXTENSION: &str = "js";
/// The extension Oxc reads JavaScript with JSX by.
pub(super) const SCRIPT_JSX_EXTENSION: &str = "jsx";
/// The extension Oxc reads JavaScript that is always a module by.
pub(super) const SCRIPT_MODULE_EXTENSION: &str = "mjs";
/// The extension Oxc reads JavaScript that is always `CommonJS` by.
pub(super) const SCRIPT_COMMONJS_EXTENSION: &str = "cjs";

/// The flags of a pattern whose call passes them as an argument the source does not settle.
pub(super) const UNKNOWN_FLAGS: &str = "unknown";
/// The flags of a pattern whose call passes no second argument: it states none.
pub(super) const NO_FLAGS: &str = "";
/// The pattern the library reads flags with when the call gives no pattern string: an empty string literal, which it always parses.
pub(super) const EMPTY_PATTERN: &str = "\"\"";
/// Soft item capacity retained in `OxcBuffers` vectors between file walks.
pub(super) const ARENA_RETAIN_ITEMS: usize = 2_048_usize;
/// Maximum `oxc_allocator::Allocator` chunk capacity retained across files (`256 KiB`).
pub(super) const ALLOCATOR_RETAIN_BYTES: usize = 256 * 1024;
/// Debug field label for `OxcBuffers`'s retained bumpalo allocator capacity.
pub(super) const DEBUG_FIELD_ALLOCATOR_CAPACITY: &str = "allocator_capacity";
/// Base synthetic local position for lazily parsed regex pattern nodes (high-bit disjoint from
/// `FileColumns` element positions `0..element_count` and diagnostics `0x8000_0000..`).
pub(super) const PATTERN_ELEMENT_BASE: u32 = 0xC000_0000_u32;

/// Catalog spelling for `parameter`.
pub(super) const PARAMETER: &str = "parameter";

/// Catalog spelling for `function`.
pub(super) const FUNCTION: &str = "function";

/// Catalog spelling for `import`.
pub(super) const IMPORT: &str = "import";

/// Catalog spelling for `class`.
pub(super) const CLASS: &str = "class";

/// Catalog spelling for `catch`.
pub(super) const CATCH: &str = "catch";

/// Catalog spelling for `enum`.
pub(super) const ENUM: &str = "enum";

/// Catalog spelling for `interface`.
pub(super) const INTERFACE: &str = "interface";

/// Catalog spelling for `variable`.
pub(super) const VARIABLE: &str = "variable";
/// Direct quoted initializer.
pub(super) const STRING_TARGET: &str = "string";
/// Direct template initializer.
pub(super) const TEMPLATE_TARGET: &str = "template";
/// First declaration.
pub(super) const PRIMARY: &str = "primary";
/// Redeclaration.
pub(super) const ADDITIONAL: &str = "additional";
/// Namespace import.
pub(super) const NAMESPACE: &str = "namespace";

/// Import assignment declaration.
pub(super) const IMPORT_EQUALS: &str = "import-equals";
/// Parser spelling for global this.
pub(super) const GLOBAL_THIS: &str = "globalThis";
/// Parser spelling for global.
pub(super) const GLOBAL: &str = "global";
/// Parser spelling for window.
pub(super) const WINDOW: &str = "window";
/// Parser spelling for hex escape.
pub(super) const HEX_ESCAPE: &str = "\\x";
/// Parser spelling for unicode escape.
pub(super) const UNICODE_ESCAPE: &str = "\\u";
