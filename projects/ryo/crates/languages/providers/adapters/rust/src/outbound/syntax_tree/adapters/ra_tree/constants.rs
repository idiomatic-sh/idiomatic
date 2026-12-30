//! Fixed constants for the zero-copy `ra_ap_syntax` tree adapter.

use super::types::Radix;
use crate::domain::labels::types::Field;

/// Behavioral identity digest for the `ra_ap_syntax` Rust adapter.
pub(super) const PROVIDER_IDENTITY: &str = "rust:ra_tree";

/// Empty text constant used when a literal or attribute path has no suffix/segment.
pub(super) const EMPTY_TEXT: &str = "";

/// Leading UTF-8 BOM preserved on the root `SOURCE_FILE` span.
pub(super) const BOM: &str = "\u{feff}";

/// Raw identifier prefix stripped when normalizing attribute paths.
pub(super) const RAW_PREFIX: &str = "r#";

/// Shebang line prefix skipped when checking frontmatter boundaries.
pub(super) const SHEBANG_PREFIX: &str = "#!";

/// Frontmatter opening fence checked before passing source to `ra_ap_parser`.
pub(super) const FRONTMATTER_FENCE: &str = "---";

/// Block comment closing delimiter.
pub(super) const BLOCK_COMMENT_END: &str = "*/";

/// Path separator for Rust qualified paths and attribute paths.
pub(super) const PATH_SEPARATOR: &str = "::";

/// Self-segment spelling inside Rust `use` trees.
pub(super) const SELF_SEGMENT: &str = "self";

/// Suppressing lint attribute level names.
pub(super) const SILENT_LEVELS: [&str; 2] = ["allow", "expect"];

/// Default diagnostic lint attribute level name.
pub(super) const WARN_LEVEL: &str = "warn";

/// Explicit error lint attribute level names.
pub(super) const ERROR_LEVELS: [&str; 2] = ["deny", "forbid"];

/// Initial capacity of the explicit preorder traversal stack.
pub(super) const WALK_STACK_INIT_CAP: usize = 32;

/// Measurement point for worker storage allocation.
pub(super) const POINT_STORAGE: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.storage";

/// Measurement point for capability contract construction.
pub(super) const POINT_CAPABILITIES: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.capabilities";

/// Measurement point for provider identity lookup.
pub(super) const POINT_PROVIDER_IDENTITY: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.provider_identity";

/// Measurement point for grammar parsing.
pub(super) const POINT_PARSE: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.parse";

/// Measurement point for lazy comment materialization.
pub(super) const POINT_COMMENTS: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.comments";

/// Measurement point for lazy lexical scope and binding resolution.
pub(super) const POINT_BINDINGS: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.bindings";

/// Measurement point for scoped directive extraction.
pub(super) const POINT_DIRECTIVES: &str =
    "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.directives";

/// Rust multi-valued grammar fields declared in `ProviderCapabilities`.
pub(super) const MULTI_VALUED_FIELDS: [Field; 11] = [
    Field::Attrs,
    Field::Items,
    Field::Statements,
    Field::Fields,
    Field::Variants,
    Field::Params,
    Field::Args,
    Field::Arms,
    Field::Bounds,
    Field::Predicates,
    Field::UseTree,
];

/// Rust defaults unconstrained integer operands to 32-bit signed integers.
pub(super) const I32_SUFFIX: &str = "i32";

/// Unsigned integers with the same bit width as the default signed type.
pub(super) const U32_SUFFIX: &str = "u32";

/// The suffixes that make a numeric literal an integer of a type.
pub(super) const INTEGER_SUFFIXES: [&str; 12] = [
    "u8", "i8", "u16", "i16", U32_SUFFIX, I32_SUFFIX, "u64", "i64", "u128", "i128", "usize",
    "isize",
];

/// The suffix of a 32-bit float, whose value is rounded to `f32` before it is written as binary64.
pub(super) const F32_SUFFIX: &str = "f32";

/// The suffix of a 64-bit float.
pub(super) const F64_SUFFIX: &str = "f64";

/// The prefixes of integer literals in bases other than ten, each with its base.
pub(super) const BASES: [(&str, u32); 3] = [("0x", 16), ("0o", 8), ("0b", 2)];

/// Invalid uppercase radix prefixes rejected when splitting integer literal parts.
pub(super) const UPPER_BASES: [&str; 3] = ["0X", "0O", "0B"];

/// The base of an integer literal written without a prefix.
pub(super) const DECIMAL: Radix = Radix(10);

/// Soft retained byte capacity cap for reusable invalid-UTF-8 repair scratch.
pub(super) const REPAIRED_SOFT_CAP: usize = 64 * 1024;

/// Rust wildcard discard identifier spelling.
pub(super) const WILDCARD_IDENT: &str = "_";

/// Lexical binding kind label for local pattern variables (`let`, `for`, `match`, `if let`).
pub(super) const BINDING_KIND_VARIABLE: &str = "variable";
/// Lexical binding kind label for function or closure parameters (including `self`).
pub(super) const BINDING_KIND_PARAMETER: &str = "parameter";
/// Lexical binding kind label for `fn` items.
pub(super) const BINDING_KIND_FUNCTION: &str = "function";
/// Lexical binding kind label for `struct`, `enum`, `trait`, `type`, or generic type parameters.
pub(super) const BINDING_KIND_TYPE: &str = "type";
/// Lexical binding kind label for `const` items or const generic parameters.
pub(super) const BINDING_KIND_CONST: &str = "const";
/// Lexical binding kind label for `static` items.
pub(super) const BINDING_KIND_STATIC: &str = "static";
/// Lexical binding kind label for `mod` items.
pub(super) const BINDING_KIND_MODULE: &str = "module";
/// Lexical binding kind label for `use` imports.
pub(super) const BINDING_KIND_IMPORT: &str = "import";

/// Sorted Rust built-in primitive type and `Self` spellings.
pub(super) const RUST_BUILTIN_TYPES: [&str; 18] = [
    "Self", "bool", "char", "f32", "f64", "i128", "i16", "i32", "i64", "i8", "isize", "str",
    "u128", "u16", "u32", "u64", "u8", "usize",
];
