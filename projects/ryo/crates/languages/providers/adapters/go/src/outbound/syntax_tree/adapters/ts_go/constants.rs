//! Lexical, binding, and worker-storage retention constants for the pure-Rust flat Go adapter.

/// Behavioral identity string for the pure-Rust flat Go syntax-tree adapter.
pub(super) const PROVIDER_IDENTITY: &str = "go:ts_go";

/// Empty text fallback constant for out-of-bounds node text queries.
pub(super) const EMPTY_TEXT: &str = "";

/// Hexadecimal integer literal lowercase prefix.
pub(super) const HEX_LOWER: &str = "0x";

/// Hexadecimal integer literal uppercase prefix.
pub(super) const HEX_UPPER: &str = "0X";

/// Octal integer literal lowercase prefix.
pub(super) const OCT_LOWER: &str = "0o";

/// Octal integer literal uppercase prefix.
pub(super) const OCT_UPPER: &str = "0O";

/// Binary integer literal lowercase prefix.
pub(super) const BIN_LOWER: &str = "0b";

/// Binary integer literal uppercase prefix.
pub(super) const BIN_UPPER: &str = "0B";

/// Go binding kind name `import`.
pub(super) const BINDING_KIND_IMPORT: &str = "import";
/// Go binding kind name `const`.
pub(super) const BINDING_KIND_CONST: &str = "const";
/// Go binding kind name `var`.
pub(super) const BINDING_KIND_VAR: &str = "var";
/// Go binding kind name `type`.
pub(super) const BINDING_KIND_TYPE: &str = "type";
/// Go binding kind name `function`.
pub(super) const BINDING_KIND_FUNCTION: &str = "function";
/// Go binding kind name `parameter`.
pub(super) const BINDING_KIND_PARAMETER: &str = "parameter";
/// Go binding kind name `receiver`.
pub(super) const BINDING_KIND_RECEIVER: &str = "receiver";
/// Go binding kind name `result`.
pub(super) const BINDING_KIND_RESULT: &str = "result";

/// Go blank identifier spelling.
pub(super) const BLANK_IDENT: &str = "_";

/// Primary declaration item key for `SyntaxProperty::BindingDeclaration`.
pub(super) const PRIMARY_DECL: &str = "primary";

/// Additional declaration item key for `SyntaxProperty::BindingDeclaration`.
pub(super) const ADDITIONAL_DECL: &str = "additional";

/// Sorted list of Go universe-block predeclared identifiers (Go 1.21+).
pub(super) const GO_BUILTINS: &[&str] = &[
    "any",
    "append",
    "bool",
    "byte",
    "cap",
    "clear",
    "close",
    "comparable",
    "complex",
    "complex128",
    "complex64",
    "copy",
    "delete",
    "error",
    "false",
    "float32",
    "float64",
    "imag",
    "int",
    "int16",
    "int32",
    "int64",
    "int8",
    "iota",
    "len",
    "make",
    "max",
    "min",
    "new",
    "nil",
    "panic",
    "print",
    "println",
    "real",
    "recover",
    "rune",
    "string",
    "true",
    "uint",
    "uint16",
    "uint32",
    "uint64",
    "uint8",
    "uintptr",
];

/// Retained symbol capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_SYMBOLS_RETAIN_CAP: usize = 512_usize;

/// Retained occurrence map capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_OCCURRENCES_RETAIN_CAP: usize = 2_048_usize;

/// Retained scope-node map capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_SCOPES_RETAIN_CAP: usize = 256_usize;

/// Retained additional-declaration buffer capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_EXTRA_DECLS_RETAIN_CAP: usize = 16_usize;

/// Retained scope and undo-mark stack capacity cap in worker-local `GoBindingsBuf`.
pub(super) const BINDING_STACK_RETAIN_CAP: usize = 64_usize;

/// Retained raw comments buffer capacity cap in worker-local `TsGoStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;
