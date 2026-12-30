//! Constants for the flat-preorder `ts_yaml` syntax-tree adapter.

/// Stable provider identity digest for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "yaml:ts_yaml";

/// Hexadecimal integer literal prefix in YAML 1.2.
pub(super) const HEX_PREFIX: &str = "0x";

/// Octal integer literal prefix in YAML 1.2.
pub(super) const OCT_PREFIX: &str = "0o";

/// Empty UTF-8 text constant.
pub(super) const EMPTY_TEXT: &str = "";

/// Empty byte slice constant.
pub(super) const EMPTY_BYTES: &[u8] = b"";

/// Double-quote byte delimiter.
pub(super) const DOUBLE_QUOTE_BYTES: &[u8] = b"\"";

/// Single-quote byte delimiter.
pub(super) const SINGLE_QUOTE_BYTES: &[u8] = b"'";

/// Anchor `&` prefix bytes.
pub(super) const AMPERSAND_BYTES: &[u8] = b"&";

/// Alias `*` prefix bytes.
pub(super) const STAR_BYTES: &[u8] = b"*";

/// Escaped double-quote sequence for canonical string serialization.
pub(super) const ESCAPED_DOUBLE_QUOTE: &str = "\\\"";

/// Escaped backslash sequence for canonical string serialization.
pub(super) const ESCAPED_BACKSLASH: &str = "\\\\";

/// Escaped newline sequence for canonical string serialization.
pub(super) const ESCAPED_LF: &str = "\\n";

/// Escaped carriage-return sequence for canonical string serialization.
pub(super) const ESCAPED_CR: &str = "\\r";

/// Escaped tab sequence for canonical string serialization.
pub(super) const ESCAPED_TAB: &str = "\\t";

/// Canonical integer key prefix.
pub(super) const EXPR_INT_PREFIX: &str = "i:";

/// Canonical raw-integer fallback key prefix for out-of-range integers.
pub(super) const EXPR_INT_RAW_PREFIX: &str = "i_raw:";

/// Canonical float key prefix.
pub(super) const EXPR_FLOAT_PREFIX: &str = "f:";

/// Canonical boolean true key literal.
pub(super) const EXPR_BOOL_TRUE: &str = "b:true";

/// Canonical boolean false key literal.
pub(super) const EXPR_BOOL_FALSE: &str = "b:false";

/// Canonical boolean key prefix.
pub(super) const EXPR_BOOL_PREFIX: &str = "b:";

/// YAML 1.2 lowercase boolean true literal.
pub(super) const YAML_TRUE_LIT: &str = "true";

/// YAML 1.2 lowercase boolean false literal.
pub(super) const YAML_FALSE_LIT: &str = "false";

/// Canonical null key literal.
pub(super) const EXPR_NULL_LIT: &str = "null";

/// Canonical standalone pair opening prefix.
pub(super) const EXPR_PAIR_OPEN: &str = "p(";

/// Canonical closing parenthesis delimiter.
pub(super) const EXPR_CLOSE_PAREN: &str = ")";

/// Canonical key-value colon separator.
pub(super) const EXPR_COLON: &str = ":";

/// Canonical explicit YAML tag prefix.
pub(super) const EXPR_TAG_PREFIX: &str = "t:";

/// RFC 6901 escaped tilde sequence.
pub(super) const RFC6901_TILDE_ESCAPE: &str = "~0";

/// RFC 6901 escaped slash sequence.
pub(super) const RFC6901_SLASH_ESCAPE: &str = "~1";

/// Document start marker bytes (`---`).
pub(super) const DOC_START_MARKER: [u8; 3] = *b"---";

/// Document end marker bytes (`...`).
pub(super) const DOC_END_MARKER: [u8; 3] = *b"...";

/// Maximum scratch UTF-8 bytes retained between decoded YAML scalar fact lookups.
pub(super) const FACT_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Retained raw comment buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const COMMENTS_RETAIN_CAP: usize = 256_usize;

/// Retained syntax-error diagnostic buffer capacity cap in worker-local `TsYamlStorage`.
pub(super) const DIAGNOSTICS_RETAIN_CAP: usize = 64_usize;

/// Upper bound on retained canonical output scratch bytes between `expression_key` calls.
pub(super) const EXPR_OUT_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on retained iterative stack slots between `expression_key` calls.
pub(super) const EXPR_STACK_RETAIN_CAP: usize = 256_usize;

/// Upper bound on retained mapping reorder buffer bytes.
pub(super) const EXPR_REORDER_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on empty canonical output buffer capacity after mapping completion.
pub(super) const EXPR_OUT_HARD_CAP: usize = 65_536_usize;

/// Initial ancestor stack capacity during linear preorder pointer table construction.
pub(super) const POINTER_STACK_INIT_CAP: usize = 64_usize;

/// Upper bound on scratch UTF-8 output buffer retained between pointer materializations.
pub(super) const POINTER_SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on scratch segment-stack slots retained between pointer materializations.
pub(super) const POINTER_SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// Maximum retained capacity of one formatted segment scratch buffer during pointer table build.
pub(super) const POINTER_SEG_SCRATCH_CAP: usize = 256_usize;

/// Sentinel encoding excluded pointer entry inside a 4-byte `CompactPointerEntry`.
pub(super) const POINTER_ENTRY_EXCLUDED: u32 = u32::MAX;

/// Sentinel encoding root pointer entry inside a 4-byte `CompactPointerEntry`.
pub(super) const POINTER_ENTRY_ROOT: u32 = u32::MAX - 1_u32;

/// Sentinel encoding unrepresentable pointer entry inside a 4-byte `CompactPointerEntry`.
pub(super) const POINTER_ENTRY_UNREPRESENTABLE: u32 = u32::MAX - 2_u32;

/// Maximum valid dense `PointerNodeIdx` representable without colliding with sentinels.
pub(super) const POINTER_MAX_NODE_IDX: u32 = u32::MAX - 3_u32;

/// Sentinel encoding root parent inside a 4-byte `CompactParent`.
pub(super) const POINTER_PARENT_ROOT: u32 = u32::MAX;
