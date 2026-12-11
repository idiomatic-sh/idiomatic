//! The text the `oxc_parser` adapter reads with.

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

/// The name of ECMAScript's global regular-expression constructor: a string its call takes first is a pattern.
pub(super) const PATTERN_CONSTRUCTOR: &str = "RegExp";
/// The flags of a pattern whose call passes them as an argument the source does not settle.
pub(super) const UNKNOWN_FLAGS: &str = "unknown";
/// The flags of a pattern whose call passes no second argument: it states none.
pub(super) const NO_FLAGS: &str = "";
/// The pattern the library reads flags with when the call gives no pattern string: an empty string literal, which it always parses.
pub(super) const EMPTY_PATTERN: &str = "\"\"";
/// Sentinel index representing an absent handle or offset in the flat projection arena.
pub(super) const NO_INDEX: u32 = u32::MAX;
/// High-bit tag distinguishing a leaf handle from an AST node handle inside `PieceHandle`.
pub(super) const LEAF_TAG: u32 = 1_u32 << 31_u32;
/// Maximum retained element capacity in the reusable sibling scratch buffer before releasing giant-file storage.
pub(super) const SCRATCH_RETAIN_LIMIT: usize = 32_768_usize;
