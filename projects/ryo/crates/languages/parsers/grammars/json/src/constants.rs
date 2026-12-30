//! Bounded storage retention limits, lookup tables, keyword slices, and diagnostic messages for `ryo_parser_json`.

/// Initial explicit container-frame stack capacity allocated on fresh worker storage.
pub(crate) const PARSE_STACK_INIT_CAP: usize = 32_usize;

/// Estimated average UTF-8 source bytes per flat JSON AST node used to pre-reserve node storage.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 18_usize;

/// Minimum flat-node buffer capacity reserved before parsing any document.
pub(crate) const MIN_NODE_CAP: usize = 16_usize;

/// Maximum flat-node slots retained on [`crate::JsonParserStorage`] after `reset_storage` (~1 MiB).
pub const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum open-container stack frames retained on [`crate::JsonParserStorage`] after `reset_storage`.
pub const RETAIN_STACK_CAP: usize = 1_024_usize;

/// Invalid-nibble sentinel inside [`HEX_NIBBLE_LUT`].
pub(crate) const BAD_HEX: u8 = 0xFF_u8;

/// Lookup table mapping every byte (`0..=255`) to its ASCII hex nibble (`0..=15`) or [`BAD_HEX`].
#[rustfmt::skip]
pub(crate) const HEX_NIBBLE_LUT: [u8; 256] = [
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    0_u8,    1_u8,    2_u8,    3_u8,    4_u8,    5_u8,    6_u8,    7_u8,
    8_u8,    9_u8,    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, 10_u8,   11_u8,   12_u8,   13_u8,   14_u8,   15_u8,   BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, 10_u8,   11_u8,   12_u8,   13_u8,   14_u8,   15_u8,   BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
    BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX, BAD_HEX,
];

/// UTF-8 byte sequence for JSON boolean literal `true`.
pub(crate) const KW_TRUE: &[u8] = b"true";

/// UTF-8 byte sequence for JSON boolean literal `false`.
pub(crate) const KW_FALSE: &[u8] = b"false";

/// UTF-8 byte sequence for JSON null literal `null`.
pub(crate) const KW_NULL: &[u8] = b"null";

/// Diagnostic message for an empty strict JSON document.
pub(crate) const ERR_EXPECTED_VALUE: &str = "expected JSON value";

/// Diagnostic message for a trailing backslash at end of input.
pub(crate) const ERR_UNTERMINATED_ESCAPE: &str = "unterminated escape sequence";

/// Diagnostic message for a malformed `\uNNNN` escape sequence.
pub(crate) const ERR_INVALID_UNICODE_ESCAPE: &str = "invalid unicode escape";

/// Diagnostic message for a high surrogate not followed by a `\uNNNN` low surrogate.
pub(crate) const ERR_UNPAIRED_HIGH_SURROGATE: &str = "unpaired high unicode surrogate";

/// Diagnostic message for an out-of-range or malformed low surrogate escape.
pub(crate) const ERR_INVALID_LOW_SURROGATE: &str = "invalid low unicode surrogate";

/// Diagnostic message for a standalone low surrogate escape.
pub(crate) const ERR_UNPAIRED_LOW_SURROGATE: &str = "unpaired low unicode surrogate";

/// Diagnostic message for an unrecognized backslash escape character.
pub(crate) const ERR_INVALID_ESCAPE: &str = "invalid escape sequence";

/// Diagnostic message for an unclosed `/* ...` block comment in JSONC.
pub(crate) const ERR_UNTERMINATED_BLOCK_COMMENT: &str = "unterminated block comment";

/// Diagnostic message for a raw ASCII control character inside a string literal.
pub(crate) const ERR_UNESCAPED_CONTROL_CHAR: &str = "unescaped control character in string";

/// Diagnostic message for an unclosed double-quoted string literal.
pub(crate) const ERR_UNTERMINATED_STRING: &str = "unterminated string literal";

/// Diagnostic message for a JSON number with an illegal leading zero.
pub(crate) const ERR_LEADING_ZERO: &str = "leading zero in number literal";

/// Diagnostic message for a syntactically invalid number token.
pub(crate) const ERR_INVALID_NUMBER: &str = "invalid number literal";

/// Diagnostic message for a decimal point without following fractional digits.
pub(crate) const ERR_MISSING_FRAC_DIGITS: &str = "missing fractional digits in number";

/// Diagnostic message for an exponent marker without following digits.
pub(crate) const ERR_MISSING_EXP_DIGITS: &str = "missing exponent digits in number";

/// Diagnostic message for an unrecognized keyword literal token.
pub(crate) const ERR_INVALID_LITERAL: &str = "invalid literal token";

/// Diagnostic message for identifier characters immediately trailing a keyword literal.
pub(crate) const ERR_TRAILING_IDENT_CHAR: &str = "unexpected trailing identifier character";

/// Diagnostic message for an unexpected end of input where a value was required.
pub(crate) const ERR_UNEXPECTED_EOF: &str = "unexpected end of input";

/// Diagnostic message for an unexpected character where a value was required.
pub(crate) const ERR_UNEXPECTED_CHAR: &str = "unexpected character";

/// Diagnostic message for a non-string token where an object member key was required.
pub(crate) const ERR_EXPECTED_MEMBER_KEY: &str = "expected object member string key";

/// Diagnostic message for an unclosed `{ ...` object container.
pub(crate) const ERR_UNTERMINATED_OBJECT: &str = "unterminated object";

/// Diagnostic message for a missing `:` separator after an object member key.
pub(crate) const ERR_EXPECTED_COLON: &str = "expected `:` after object member key";

/// Diagnostic message for a missing `,` or `}` separator inside an object.
pub(crate) const ERR_EXPECTED_OBJECT_SEP: &str = "expected `,` or `}` in object";

/// Diagnostic message for an unreachable parser state transition.
pub(crate) const ERR_UNEXPECTED_STATE: &str = "unexpected parser state";

/// Diagnostic message for an unclosed `[ ...` array container.
pub(crate) const ERR_UNTERMINATED_ARRAY: &str = "unterminated array";

/// Diagnostic message for a missing `,` or `]` separator inside an array.
pub(crate) const ERR_EXPECTED_ARRAY_SEP: &str = "expected `,` or `]` in array";

/// Diagnostic message for extra non-trivia tokens after the top-level JSON value.
pub(crate) const ERR_UNEXPECTED_TRAILING_TOKEN: &str = "unexpected trailing token";
