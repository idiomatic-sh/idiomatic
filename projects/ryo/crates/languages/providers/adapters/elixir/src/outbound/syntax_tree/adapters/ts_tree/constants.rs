//! Constants for the pure-Rust flat-preorder Elixir syntax-tree adapter.

/// Behavioral identity digest advertised by the pure-Rust Elixir adapter.
pub(super) const PROVIDER_IDENTITY: &str = "elixir:ts_tree";

/// Debug struct label for `ExTreeStorage`.
pub(super) const DEBUG_STORAGE_NAME: &str = "ExTreeStorage";
/// Debug field label for parser retained bytes.
pub(super) const DEBUG_PARSER_RETAINED_BYTES: &str = "parser_retained_bytes";
/// Debug field label for comments buffer capacity.
pub(super) const DEBUG_COMMENTS_CAP: &str = "comments_cap";

/// Prefix for hexadecimal integer literals (`0x`).
pub(super) const HEX_LOWER: &str = "0x";
/// Prefix for uppercase hexadecimal integer literals (`0X`).
pub(super) const HEX_UPPER: &str = "0X";
/// Prefix for octal integer literals (`0o`).
pub(super) const OCT_LOWER: &str = "0o";
/// Prefix for uppercase octal integer literals (`0O`).
pub(super) const OCT_UPPER: &str = "0O";
/// Prefix for binary integer literals (`0b`).
pub(super) const BIN_LOWER: &str = "0b";
/// Prefix for uppercase binary integer literals (`0B`).
pub(super) const BIN_UPPER: &str = "0B";

/// Escape prefix for Unicode codepoint escapes (`\u{...}`).
pub(super) const ESCAPE_UNICODE_OPEN: &str = "u{";
/// Escape prefix for hex brace escapes (`\x{...}`).
pub(super) const ESCAPE_HEX_OPEN: &str = "x{";
/// Single-letter escape code for newline (`\n`).
pub(super) const ESCAPE_N: &str = "n";
/// Single-letter escape code for carriage return (`\r`).
pub(super) const ESCAPE_R: &str = "r";
/// Single-letter escape code for horizontal tab (`\t`).
pub(super) const ESCAPE_T: &str = "t";
/// Single-letter escape code for NUL (`\0`).
pub(super) const ESCAPE_ZERO: &str = "0";
/// Single-letter escape code for alert bell (`\a`).
pub(super) const ESCAPE_A: &str = "a";
/// Single-letter escape code for backspace (`\b`).
pub(super) const ESCAPE_B: &str = "b";
/// Single-letter escape code for delete (`\d`).
pub(super) const ESCAPE_D: &str = "d";
/// Single-letter escape code for escape (`\e`).
pub(super) const ESCAPE_E: &str = "e";
/// Single-letter escape code for form feed (`\f`).
pub(super) const ESCAPE_F: &str = "f";
/// Single-letter escape code for vertical tab (`\v`).
pub(super) const ESCAPE_V: &str = "v";
/// Single-letter escape code for backslash (`\\`).
pub(super) const ESCAPE_BACKSLASH: &str = "\\";
/// Single-letter escape code for double quote (`\"`).
pub(super) const ESCAPE_DOUBLE_QUOTE: &str = "\"";
/// Single-letter escape code for single quote (`\'`).
pub(super) const ESCAPE_SINGLE_QUOTE: &str = "'";

/// Canonical `ExpressionKey` compound node opener.
pub(super) const EXPR_KEY_NODE_OPEN: &str = "N(";
/// Empty string constant for unnamed grammar fields and replacements.
pub(super) const EMPTY_TEXT: &str = "";

/// Canonical node label for `Source`.
pub(super) const NODE_KEY_SOURCE: &str = "source";
/// Canonical node label for `AccessCall`.
pub(super) const NODE_KEY_ACCESS_CALL: &str = "access_call";
/// Canonical node label for `AfterBlock`.
pub(super) const NODE_KEY_AFTER_BLOCK: &str = "after_block";
/// Canonical node label for `Alias`.
pub(super) const NODE_KEY_ALIAS: &str = "alias";
/// Canonical node label for `AnonymousFunction`.
pub(super) const NODE_KEY_ANONYMOUS_FUNCTION: &str = "anonymous_function";
/// Canonical node label for `Arguments`.
pub(super) const NODE_KEY_ARGUMENTS: &str = "arguments";
/// Canonical node label for `Atom`.
pub(super) const NODE_KEY_ATOM: &str = "atom";
/// Canonical node label for `BinaryOperator`.
pub(super) const NODE_KEY_BINARY_OPERATOR: &str = "binary_operator";
/// Canonical node label for `Bitstring`.
pub(super) const NODE_KEY_BITSTRING: &str = "bitstring";
/// Canonical node label for `Block`.
pub(super) const NODE_KEY_BLOCK: &str = "block";
/// Canonical node label for `Body`.
pub(super) const NODE_KEY_BODY: &str = "body";
/// Canonical node label for `Boolean`.
pub(super) const NODE_KEY_BOOLEAN: &str = "boolean";
/// Canonical node label for `Call`.
pub(super) const NODE_KEY_CALL: &str = "call";
/// Canonical node label for `CatchBlock`.
pub(super) const NODE_KEY_CATCH_BLOCK: &str = "catch_block";
/// Canonical node label for `Char`.
pub(super) const NODE_KEY_CHAR: &str = "char";
/// Canonical node label for `Charlist`.
pub(super) const NODE_KEY_CHARLIST: &str = "charlist";
/// Canonical node label for `DoBlock`.
pub(super) const NODE_KEY_DO_BLOCK: &str = "do_block";
/// Canonical node label for `Dot`.
pub(super) const NODE_KEY_DOT: &str = "dot";
/// Canonical node label for `ElseBlock`.
pub(super) const NODE_KEY_ELSE_BLOCK: &str = "else_block";
/// Canonical node label for `EscapeSequence`.
pub(super) const NODE_KEY_ESCAPE_SEQUENCE: &str = "escape_sequence";
/// Canonical node label for `Float`.
pub(super) const NODE_KEY_FLOAT: &str = "float";
/// Canonical node label for `Identifier`.
pub(super) const NODE_KEY_IDENTIFIER: &str = "identifier";
/// Canonical node label for `Integer`.
pub(super) const NODE_KEY_INTEGER: &str = "integer";
/// Canonical node label for `Interpolation`.
pub(super) const NODE_KEY_INTERPOLATION: &str = "interpolation";
/// Canonical node label for `Keyword`.
pub(super) const NODE_KEY_KEYWORD: &str = "keyword";
/// Canonical node label for `Keywords`.
pub(super) const NODE_KEY_KEYWORDS: &str = "keywords";
/// Canonical node label for `List`.
pub(super) const NODE_KEY_LIST: &str = "list";
/// Canonical node label for `Map`.
pub(super) const NODE_KEY_MAP: &str = "map";
/// Canonical node label for `MapContent`.
pub(super) const NODE_KEY_MAP_CONTENT: &str = "map_content";
/// Canonical node label for `Nil`.
pub(super) const NODE_KEY_NIL: &str = "nil";
/// Canonical node label for `OperatorIdentifier`.
pub(super) const NODE_KEY_OPERATOR_IDENTIFIER: &str = "operator_identifier";
/// Canonical node label for `Pair`.
pub(super) const NODE_KEY_PAIR: &str = "pair";
/// Canonical node label for `QuotedAtom`.
pub(super) const NODE_KEY_QUOTED_ATOM: &str = "quoted_atom";
/// Canonical node label for `QuotedContent`.
pub(super) const NODE_KEY_QUOTED_CONTENT: &str = "quoted_content";
/// Canonical node label for `QuotedKeyword`.
pub(super) const NODE_KEY_QUOTED_KEYWORD: &str = "quoted_keyword";
/// Canonical node label for `RescueBlock`.
pub(super) const NODE_KEY_RESCUE_BLOCK: &str = "rescue_block";
/// Canonical node label for `Sigil`.
pub(super) const NODE_KEY_SIGIL: &str = "sigil";
/// Canonical node label for `SigilModifiers`.
pub(super) const NODE_KEY_SIGIL_MODIFIERS: &str = "sigil_modifiers";
/// Canonical node label for `SigilName`.
pub(super) const NODE_KEY_SIGIL_NAME: &str = "sigil_name";
/// Canonical node label for `StabClause`.
pub(super) const NODE_KEY_STAB_CLAUSE: &str = "stab_clause";
/// Canonical node label for `String`.
pub(super) const NODE_KEY_STRING: &str = "string";
/// Canonical node label for `Struct`.
pub(super) const NODE_KEY_STRUCT: &str = "struct";
/// Canonical node label for `Tuple`.
pub(super) const NODE_KEY_TUPLE: &str = "tuple";
/// Canonical node label for `UnaryOperator`.
pub(super) const NODE_KEY_UNARY_OPERATOR: &str = "unary_operator";

/// Canonical field label for `Key`.
pub(super) const FIELD_KEY_KEY: &str = "key";
/// Canonical field label for `Left`.
pub(super) const FIELD_KEY_LEFT: &str = "left";
/// Canonical field label for `Operand`.
pub(super) const FIELD_KEY_OPERAND: &str = "operand";
/// Canonical field label for `Operator`.
pub(super) const FIELD_KEY_OPERATOR: &str = "operator";
/// Canonical field label for `QuotedEnd`.
pub(super) const FIELD_KEY_QUOTED_END: &str = "quoted_end";
/// Canonical field label for `QuotedStart`.
pub(super) const FIELD_KEY_QUOTED_START: &str = "quoted_start";
/// Canonical field label for `Right`.
pub(super) const FIELD_KEY_RIGHT: &str = "right";
/// Canonical field label for `Target`.
pub(super) const FIELD_KEY_TARGET: &str = "target";
/// Canonical field label for `Value`.
pub(super) const FIELD_KEY_VALUE: &str = "value";

/// Elixir root namespace prefix stripped during alias normalization.
pub(super) const ELIXIR_NAMESPACE_PREFIX: &str = "Elixir.";
/// Special compile-time current-module macro identifier.
pub(super) const CURRENT_MODULE_MACRO: &str = "__MODULE__";
/// Keyword option name for explicit module alias renaming (`as:`).
pub(super) const AS_OPTION_KEY: &str = "as";
/// Wildcard underscore identifier ignored for binding declarations and reads.
pub(super) const WILDCARD_IDENT: &str = "_";

/// Binding category label for function definitions.
pub(super) const BINDING_KIND_FUNCTION: &str = "function";
/// Binding category label for local variables.
pub(super) const BINDING_KIND_VARIABLE: &str = "variable";
/// Binding category label for parameters.
pub(super) const BINDING_KIND_PARAMETER: &str = "parameter";
/// Binding category label for generator bindings.
pub(super) const BINDING_KIND_GENERATOR: &str = "generator";
/// Binding category label for module alias directives.
pub(super) const BINDING_KIND_ALIAS: &str = "alias";

/// Elixir special form `defmodule`.
pub(super) const KW_DEFMODULE: &str = "defmodule";
/// Elixir special form `defprotocol`.
pub(super) const KW_DEFPROTOCOL: &str = "defprotocol";
/// Elixir special form `defimpl`.
pub(super) const KW_DEFIMPL: &str = "defimpl";
/// Elixir definition macro `def`.
pub(super) const KW_DEF: &str = "def";
/// Elixir definition macro `defp`.
pub(super) const KW_DEFP: &str = "defp";
/// Elixir definition macro `defmacro`.
pub(super) const KW_DEFMACRO: &str = "defmacro";
/// Elixir definition macro `defmacrop`.
pub(super) const KW_DEFMACROP: &str = "defmacrop";
/// Elixir definition macro `defguard`.
pub(super) const KW_DEFGUARD: &str = "defguard";
/// Elixir definition macro `defguardp`.
pub(super) const KW_DEFGUARDP: &str = "defguardp";
/// Elixir directive `alias`.
pub(super) const KW_ALIAS: &str = "alias";
/// Elixir directive `import`.
pub(super) const KW_IMPORT: &str = "import";
/// Elixir directive `require`.
pub(super) const KW_REQUIRE: &str = "require";
/// Elixir directive `use`.
pub(super) const KW_USE: &str = "use";
/// Elixir clause form `case`.
pub(super) const KW_CASE: &str = "case";
/// Elixir clause form `receive`.
pub(super) const KW_RECEIVE: &str = "receive";
/// Elixir clause form `try`.
pub(super) const KW_TRY: &str = "try";
/// Elixir clause form `cond`.
pub(super) const KW_COND: &str = "cond";
/// Elixir branch form `if`.
pub(super) const KW_IF: &str = "if";
/// Elixir branch form `unless`.
pub(super) const KW_UNLESS: &str = "unless";
/// Elixir generator form `with`.
pub(super) const KW_WITH: &str = "with";
/// Elixir generator form `for`.
pub(super) const KW_FOR: &str = "for";

/// Retained raw comments buffer capacity cap in worker-local `ExTreeStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;
/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
pub(super) const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;
/// Capacity bound for reusable qualified-name scratch buffers.
pub(super) const QUALIFY_SCRATCH_CAP: usize = 256_usize;

/// Standard Elixir `Kernel` module name.
pub(super) const KERNEL_MODULE: &str = "Kernel";

/// Core Elixir `Kernel` and `Kernel.SpecialForms` auto-imported functions and macros.
pub(super) const KERNEL_EXPORTS: &[&str] = &[
    "abs",
    "alias",
    "and",
    "apply",
    "binary_part",
    "binary_slice",
    "binding",
    "bit_size",
    "byte_size",
    "case",
    "ceil",
    "cond",
    "dbg",
    "def",
    "defdelegate",
    "defexception",
    "defguard",
    "defguardp",
    "defimpl",
    "defmacro",
    "defmacrop",
    "defmodule",
    "defoverridable",
    "defp",
    "defprotocol",
    "defstruct",
    "destructure",
    "div",
    "elem",
    "exit",
    "floor",
    "for",
    "function_exported?",
    "get_and_update_in",
    "get_in",
    "hd",
    "if",
    "import",
    "in",
    "inspect",
    "is_atom",
    "is_binary",
    "is_bitstring",
    "is_boolean",
    "is_exception",
    "is_float",
    "is_function",
    "is_integer",
    "is_list",
    "is_map",
    "is_map_key",
    "is_nil",
    "is_number",
    "is_pid",
    "is_port",
    "is_reference",
    "is_struct",
    "is_tuple",
    "length",
    "macro_exported?",
    "make_ref",
    "map_size",
    "match?",
    "max",
    "min",
    "node",
    "not",
    "or",
    "pop_in",
    "put_elem",
    "put_in",
    "quote",
    "raise",
    "receive",
    "rem",
    "require",
    "reraise",
    "round",
    "self",
    "send",
    "spawn",
    "spawn_link",
    "spawn_monitor",
    "struct",
    "struct!",
    "super",
    "tap",
    "then",
    "throw",
    "tl",
    "to_charlist",
    "to_string",
    "trunc",
    "try",
    "tuple_size",
    "unless",
    "unquote",
    "unquote_splicing",
    "update_in",
    "use",
    "var!",
    "with",
];
