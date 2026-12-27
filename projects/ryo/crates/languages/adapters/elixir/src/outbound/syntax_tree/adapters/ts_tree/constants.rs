//! Constants for the `tree-sitter-elixir` syntax-tree adapter.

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

/// Source byte threshold above which the C-side `tree_sitter::Parser` is released on reset.
pub(super) const PARSER_RETAIN_BYTES: usize = 256_usize * 1024_usize;

/// Retained raw comments buffer capacity cap in worker-local `ExTreeStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `ExTreeStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;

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
