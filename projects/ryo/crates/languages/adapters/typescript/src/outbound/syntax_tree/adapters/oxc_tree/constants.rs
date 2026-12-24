//! Shared constants for the zero-shadow-tree Oxc syntax-tree adapter.

/// Maximum retained Oxc arena capacity across files on one worker (256 KiB).
pub(super) const ALLOCATOR_RETAIN_BYTES: usize = 256 * 1024;

/// Synthetic meta-property identifiers for `import.meta`.
pub(super) const IMPORT_META: [&str; 2] = ["import", "meta"];

/// Synthetic meta-property identifiers for `new.target`.
pub(super) const NEW_TARGET: [&str; 2] = ["new", "target"];

/// Global constructor name for dynamic regular-expression carriers.
pub(super) const REGEXP_CONSTRUCTOR: &str = "RegExp";

/// Empty regular-expression pattern literal for zero-arg `new RegExp()`.
pub(super) const EMPTY_PATTERN: &str = "\"\"";

/// Global receiver name `globalThis`.
pub(super) const GLOBAL_THIS: &str = "globalThis";
/// Node global receiver name `global`.
pub(super) const GLOBAL: &str = "global";
/// Browser global receiver name `window`.
pub(super) const WINDOW: &str = "window";

/// Declaration item key for primary declaration in `BindingDeclaration`.
pub(super) const PRIMARY: &str = "primary";
/// Redeclaration item key for additional declarations in `BindingDeclaration`.
pub(super) const ADDITIONAL: &str = "additional";

/// Binding kind category label for namespace imports.
pub(super) const NAMESPACE: &str = "namespace";
/// Formal parameter binding kind.
pub(super) const PARAMETER: &str = "parameter";
/// Function binding kind.
pub(super) const FUNCTION: &str = "function";
/// TypeScript `import x =` binding kind.
pub(super) const IMPORT_EQUALS: &str = "import-equals";
/// ES module import binding kind.
pub(super) const IMPORT: &str = "import";
/// Class declaration binding kind.
pub(super) const CLASS: &str = "class";
/// Catch clause binding kind.
pub(super) const CATCH: &str = "catch";
/// TypeScript enum binding kind.
pub(super) const ENUM: &str = "enum";
/// TypeScript interface binding kind.
pub(super) const INTERFACE: &str = "interface";
/// Ordinary variable binding kind.
pub(super) const VARIABLE: &str = "variable";

/// Binding target item key for string literal aliases.
pub(super) const STRING_TARGET: &str = "string";
/// Binding target item key for template literal aliases.
pub(super) const TEMPLATE_TARGET: &str = "template";
/// Prefix used for `new Ctor` binding targets.
pub(super) const NEW_PREFIX: &str = "new ";

/// Escape prefix marker for hexadecimal regex escapes.
pub(super) const HEX_ESCAPE: &str = "\\x";
/// Escape prefix marker for Unicode regex escapes.
pub(super) const UNICODE_ESCAPE: &str = "\\u";
/// Slash delimiter for regular-expression literals.
pub(super) const REGEX_DELIMITER: char = '/';
/// Backslash marker for escaped strings.
pub(super) const ESCAPE_MARKER: char = '\\';

/// Canonical expression-key markers.
pub(super) const KEY_WRAPPER: &str = "wrapper";
/// Numeric tag in `ExpressionKey`.
pub(super) const KEY_NUMBER: &str = ":number:";
/// `BigInt` tag in `ExpressionKey`.
pub(super) const KEY_BIGINT: &str = ":bigint";
/// String tag in `ExpressionKey`.
pub(super) const KEY_STRING: &str = ":string";
/// Optional member/call operator tag.
pub(super) const KEY_OPT_CHAIN: &str = "?.";
/// Optional computed member operator tag.
pub(super) const KEY_OPT_INDEX: &str = "?.[]";
/// Computed member operator tag.
pub(super) const KEY_INDEX: &str = "[]";
/// Optional private member operator tag.
pub(super) const KEY_OPT_PRIVATE: &str = "?.#";
/// Non-computed member operator tag.
pub(super) const KEY_DOT: &str = ".";
/// Object method property tag.
pub(super) const KEY_METHOD: &str = "method";
/// Object init property tag.
pub(super) const KEY_INIT: &str = "init";
/// Getter property/method tag.
pub(super) const KEY_GET: &str = "get";
/// Setter property/method tag.
pub(super) const KEY_SET: &str = "set";
/// Constructor method tag.
pub(super) const KEY_CONSTRUCTOR: &str = "constructor";
/// Expression-bodied arrow tag.
pub(super) const KEY_EXPRESSION: &str = "expression";
/// Block-bodied arrow tag.
pub(super) const KEY_BLOCK: &str = "block";
/// Delegating yield or generator tag.
pub(super) const KEY_STAR: &str = "*";
/// Async generator function tag.
pub(super) const KEY_ASYNC_STAR: &str = "async*";
/// Async function tag.
pub(super) const KEY_ASYNC: &str = "async";
/// `import.meta` key tag.
pub(super) const KEY_IMPORT_META: &str = "import.meta";
/// `new.target` key tag.
pub(super) const KEY_NEW_TARGET: &str = "new.target";

/// Extensions mapped to Oxc `SourceType`.
pub(super) const PLAIN_EXTENSION: &str = "ts";
/// TypeScript JSX extension.
pub(super) const JSX_EXTENSION: &str = "tsx";
/// TypeScript ES module extension.
pub(super) const MODULE_EXTENSION: &str = "mts";
/// TypeScript `CommonJS` extension.
pub(super) const COMMONJS_EXTENSION: &str = "cts";
/// JavaScript extension.
pub(super) const SCRIPT_EXTENSION: &str = "js";
/// JavaScript JSX extension.
pub(super) const SCRIPT_JSX_EXTENSION: &str = "jsx";
/// JavaScript ES module extension.
pub(super) const SCRIPT_MODULE_EXTENSION: &str = "mjs";
/// JavaScript `CommonJS` extension.
pub(super) const SCRIPT_COMMONJS_EXTENSION: &str = "cjs";
