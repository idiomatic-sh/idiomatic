//! Nominal types for the flat zero-copy `jsonc_tree` syntax-tree adapter.

use jsonc_parser::common::Range;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, TokenSignificance,
};
use ryo_language::{ByteSpan, KindBits, Offset, PointName};

/// Borrowed UTF-8 JSON/JSONC source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Compact 1-byte JSON/JSONC AST production kind stored inside [`FlatJsonNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum FlatKind {
    /// Document root (`json-text`).
    JsonText,
    /// JSON object (`{ ... }`).
    Object,
    /// Object member (`"name": value`).
    Member,
    /// JSON array (`[ ... ]`).
    Array,
    /// String literal (member name or string value).
    String,
    /// Number literal.
    Number,
    /// Boolean literal (`true` or `false`).
    Boolean,
    /// Null literal (`null`).
    Null,
}

/// Compact 1-byte structural field role stored inside [`FlatJsonNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum FlatField {
    /// Unnamed positional child (array element or object member).
    None,
    /// Member key string (`member.name`).
    Name,
    /// Value child (`json-text.value` or `member.value`).
    Value,
}

/// Whether a JSON string literal contains backslash escape sequences needing on-demand decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum EscapePresence {
    /// Raw inner slice between quotes is already verbatim UTF-8 decoded text.
    Plain,
    /// Raw inner slice contains at least one backslash escape sequence.
    Escaped,
}

/// Compact 16-byte flat preorder JSON/JSONC AST node stored in a single contiguous worker buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatJsonNode {
    /// Post-BOM inclusive start byte offset in source text.
    pub(super) start: u32,
    /// Post-BOM exclusive end byte offset in source text.
    pub(super) end: u32,
    /// Exclusive preorder node index marking the end of this node's subtree.
    pub(super) subtree_end: u32,
    /// Concrete JSON AST production kind.
    pub(super) kind: FlatKind,
    /// Incoming structural field from the parent production.
    pub(super) field: FlatField,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(super) edges: SiblingEdges,
    /// Escape classification for string literals (`Plain` for non-strings).
    pub(super) escaped: EscapePresence,
}

/// Opaque 4-byte `SyntaxTreeServicePort::Node` handle indexing into the flat preorder node array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JsonNode(pub(crate) u32);

/// Reusable worker-local scratch storage for flat JSON walks.
#[derive(Debug)]
pub(crate) struct JsonTreeStorage {
    /// Reusable flat preorder AST node arena shrunk to a bounded cap between files.
    pub(crate) nodes: Vec<FlatJsonNode>,
    /// Reusable buffer of syntax-error spans across files.
    pub(crate) errors: Vec<ByteSpan>,
}

/// One lazily scanned lexical token from `jsonc_parser::Scanner`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScannedJsonToken {
    /// Post-BOM byte range inside the source text.
    pub(super) range: Range,
    /// Vocabulary kind bits for this lexical token.
    pub(super) kind: KindBits,
    /// Whether this token is significant or trivia.
    pub(super) significance: TokenSignificance,
}

/// Lazily materialized lexical tokens and exact `KindMask` for one JSON/JSONC file.
pub(super) struct LazyJsonTokens {
    /// All lexical tokens, comments, and contiguous whitespace trivia in source byte order.
    pub(super) tokens: Box<[ScannedJsonToken]>,
    /// Exact bitset of lexical token kinds (including whitespace) present in the file.
    pub(super) token_kinds: KindMask,
}

/// Input bundle constructing a borrowed `JsonTreeReader` for one parsed file.
pub(super) struct JsonTreeInput<'ast, I> {
    /// Flat preorder AST nodes for this file.
    pub(super) nodes: &'ast [FlatJsonNode],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `jsonc_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum JsonPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one JSON or JSONC file into the flat preorder node buffer.
    Parse,
    /// Lazily scan JSONC comments on demand.
    Comments,
}

impl From<JsonPoint> for PointName {
    fn from(point: JsonPoint) -> Self {
        match point {
            JsonPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            JsonPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            JsonPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
        }
    }
}

/// Outcome of resolving a node-local JSON syntax property.
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
    Overflow,
}

/// Classification of a JSON number literal for numeric facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JsonNumberForm {
    /// Exact integer literal without decimal point or exponent.
    Integer,
    /// Floating-point literal containing `.` or `e`/`E`.
    Float,
}
