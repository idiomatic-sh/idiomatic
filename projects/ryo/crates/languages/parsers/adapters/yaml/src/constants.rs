//! Constants, keyword byte tables, diagnostic text, and bounded worker-storage retention caps for `ryo_parser_yaml`.

/// Estimated average source bytes per flat YAML AST node used to pre-size the node buffer.
pub(crate) const BYTES_PER_NODE_ESTIMATE: usize = 6_usize;

/// Minimum initial flat node capacity allocated when parsing non-empty YAML inputs.
pub(crate) const MIN_NODE_CAP: usize = 32_usize;

/// UTF-8 Byte Order Mark bytes matched at stream start and between YAML documents.
pub(crate) const BOM_BYTES: &[u8] = "\u{FEFF}".as_bytes();

/// Sentinel byte returned past end-of-input (never appears in valid UTF-8).
pub(crate) const EOF_BYTE: u8 = 0xFF_u8;

/// Maximum byte span of a YAML 1.2 implicit simple key in block context.
pub(crate) const MAX_SIMPLE_KEY_BYTES: usize = 1_024_usize;

/// Document start indicator bytes (`---`).
pub(crate) const DOC_START_BYTES: &[u8] = b"---";

/// Document end indicator bytes (`...`).
pub(crate) const DOC_END_BYTES: &[u8] = b"...";

/// `%YAML` directive name bytes.
pub(crate) const DIRECTIVE_YAML_BYTES: &[u8] = b"%YAML";

/// `%TAG` directive name bytes.
pub(crate) const DIRECTIVE_TAG_BYTES: &[u8] = b"%TAG";

/// YAML 1.2 Core Schema null plain scalar spellings.
pub(crate) const CORE_NULL_TILDE: &[u8] = b"~";
/// YAML 1.2 Core Schema lowercase `null`.
pub(crate) const CORE_NULL_LOWER: &[u8] = b"null";
/// YAML 1.2 Core Schema titlecase `Null`.
pub(crate) const CORE_NULL_TITLE: &[u8] = b"Null";
/// YAML 1.2 Core Schema uppercase `NULL`.
pub(crate) const CORE_NULL_UPPER: &[u8] = b"NULL";

/// YAML 1.2 Core Schema lowercase `true`.
pub(crate) const CORE_TRUE_LOWER: &[u8] = b"true";
/// YAML 1.2 Core Schema titlecase `True`.
pub(crate) const CORE_TRUE_TITLE: &[u8] = b"True";
/// YAML 1.2 Core Schema uppercase `TRUE`.
pub(crate) const CORE_TRUE_UPPER: &[u8] = b"TRUE";
/// YAML 1.2 Core Schema lowercase `false`.
pub(crate) const CORE_FALSE_LOWER: &[u8] = b"false";
/// YAML 1.2 Core Schema titlecase `False`.
pub(crate) const CORE_FALSE_TITLE: &[u8] = b"False";
/// YAML 1.2 Core Schema uppercase `FALSE`.
pub(crate) const CORE_FALSE_UPPER: &[u8] = b"FALSE";

/// YAML 1.2 Core Schema `.inf`.
pub(crate) const CORE_INF_LOWER: &[u8] = b".inf";
/// YAML 1.2 Core Schema `.Inf`.
pub(crate) const CORE_INF_TITLE: &[u8] = b".Inf";
/// YAML 1.2 Core Schema `.INF`.
pub(crate) const CORE_INF_UPPER: &[u8] = b".INF";
/// YAML 1.2 Core Schema `+.inf`.
pub(crate) const CORE_POS_INF_LOWER: &[u8] = b"+.inf";
/// YAML 1.2 Core Schema `+.Inf`.
pub(crate) const CORE_POS_INF_TITLE: &[u8] = b"+.Inf";
/// YAML 1.2 Core Schema `+.INF`.
pub(crate) const CORE_POS_INF_UPPER: &[u8] = b"+.INF";
/// YAML 1.2 Core Schema `-.inf`.
pub(crate) const CORE_NEG_INF_LOWER: &[u8] = b"-.inf";
/// YAML 1.2 Core Schema `-.Inf`.
pub(crate) const CORE_NEG_INF_TITLE: &[u8] = b"-.Inf";
/// YAML 1.2 Core Schema `-.INF`.
pub(crate) const CORE_NEG_INF_UPPER: &[u8] = b"-.INF";
/// YAML 1.2 Core Schema `.nan`.
pub(crate) const CORE_NAN_LOWER: &[u8] = b".nan";
/// YAML 1.2 Core Schema `.NaN`.
pub(crate) const CORE_NAN_TITLE: &[u8] = b".NaN";
/// YAML 1.2 Core Schema `.NAN`.
pub(crate) const CORE_NAN_UPPER: &[u8] = b".NAN";

/// Diagnostic message attached to YAML 1.2 syntax errors.
pub(crate) const ERR_INVALID_YAML: &str = "invalid YAML 1.2 syntax";

/// Maximum flat YAML AST node slots retained on worker storage between files (~1 MiB at 16 B/node).
pub const RETAIN_NODE_CAP: usize = 65_536_usize;

/// Maximum sparse non-plain node-flag entries retained on worker storage between files.
pub const RETAIN_NODE_FLAG_CAP: usize = 256_usize;

/// Maximum dense 1-bit-per-node flag words retained on worker storage between files (8 KiB).
pub const RETAIN_NODE_FLAG_BITS_CAP: usize = RETAIN_NODE_CAP / 64_usize;

/// Maximum block-scalar metadata entries retained on worker storage between files.
pub const RETAIN_BLOCK_SCALAR_CAP: usize = 256_usize;

/// Maximum buffered scanner tokens retained on worker storage between files.
pub const RETAIN_SCAN_TOKEN_CAP: usize = 32_usize;

/// Maximum scanner stack entries (`simple_keys`, `active_simple_keys`, `indents`, `flow_states`) retained between files.
pub const RETAIN_SCAN_STACK_CAP: usize = 128_usize;

/// Maximum iterative parser frame slots retained on worker storage between files.
pub const RETAIN_PARSE_FRAME_CAP: usize = 256_usize;

/// Maximum `#` comment span slots retained on worker storage between files.
pub const RETAIN_COMMENT_CAP: usize = 256_usize;
