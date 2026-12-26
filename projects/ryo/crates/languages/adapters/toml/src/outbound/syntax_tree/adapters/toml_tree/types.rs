//! Nominal types for the `toml_tree` syntax-tree adapter.

use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSignificance};
use ryo_language::{ByteSpan, KindBits, Offset, PointName, TokenDemand};

/// Borrowed UTF-8 TOML source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Opaque zero-copy `SyntaxTreeServicePort::Node` handle indexing into `TomlTreeArena`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TomlNodeId(pub(crate) u32);

/// Optional link to another node inside `TomlTreeArena`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum NodeLink {
    /// No linked node exists.
    #[default]
    Absent,
    /// Linked node identifier inside the arena.
    Node(TomlNodeId),
}

/// Byte slice referencing decoded UTF-8 text inside `TomlTreeArena::decoded_text`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TextSlice {
    /// Inclusive start byte offset in `decoded_text`.
    pub(crate) start: u32,
    /// Byte length in `decoded_text`.
    pub(crate) len: u32,
}

/// Syntactic quoting form of a TOML string literal or key segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StringForm {
    /// Unquoted bare key segment.
    Bare,
    /// Basic double-quoted string `"..."`.
    Basic,
    /// Literal single-quoted string `'...'`.
    Literal,
    /// Multiline basic string `"""..."""`.
    MlBasic,
    /// Multiline literal string `'''...'''`.
    MlLiteral,
}

/// Closed TOML integer radix classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum IntegerRadixKind {
    /// Decimal integer (base 10).
    Dec,
    /// Hexadecimal integer (`0x`, base 16).
    Hex,
    /// Octal integer (`0o`, base 8).
    Oct,
    /// Binary integer (`0b`, base 2).
    Bin,
}

impl From<IntegerRadixKind> for i64 {
    fn from(radix: IntegerRadixKind) -> Self {
        match radix {
            IntegerRadixKind::Dec => 10_i64,
            IntegerRadixKind::Hex => 16_i64,
            IntegerRadixKind::Oct => 8_i64,
            IntegerRadixKind::Bin => 2_i64,
        }
    }
}

/// Closed TOML boolean value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BoolValue {
    /// Boolean `true`.
    True,
    /// Boolean `false`.
    False,
}

/// Node-kind-specific metadata decoded during parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NodeDetail {
    /// Structural container or key without direct scalar payload.
    #[default]
    None,
    /// String value or key segment with its syntactic form and decoded text.
    String {
        /// Quoting form of the source literal.
        form: StringForm,
        /// Decoded UTF-8 slice inside `TomlTreeArena::decoded_text`.
        decoded: TextSlice,
    },
    /// Decoded signed 64-bit integer value and radix.
    Integer {
        /// Source integer radix.
        radix: IntegerRadixKind,
        /// Exact decoded 64-bit signed integer value.
        value: i64,
    },
    /// Floating-point literal node.
    Float,
    /// Boolean literal node.
    Boolean(BoolValue),
    /// Date-time, local date, or local time literal node.
    Datetime,
}

/// Single AST node stored in `TomlTreeArena`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AstNode {
    /// Concrete TOML production kind.
    pub(crate) kind: Node,
    /// Structural child role under its parent.
    pub(crate) field: Field,
    /// Half-open UTF-8 byte span in original file coordinates.
    pub(crate) span: ByteSpan,
    /// First direct child node.
    pub(crate) first_child: NodeLink,
    /// Last direct child node.
    pub(crate) last_child: NodeLink,
    /// Previous direct sibling node.
    pub(crate) prev_sibling: NodeLink,
    /// Next direct sibling node.
    pub(crate) next_sibling: NodeLink,
    /// Direct child occupying `Field::Key` when present.
    pub(crate) key_child: NodeLink,
    /// Direct child occupying `Field::Value` when present.
    pub(crate) value_child: NodeLink,
    /// Decoded literal payload for scalar and key-segment nodes.
    pub(crate) detail: NodeDetail,
}

/// Lexical token or trivia slice stored when `TokenDemand::WithTokens` is active.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StoredToken {
    /// Vocabulary kind of this lexical token or extra.
    pub(crate) kind: KindBits,
    /// Half-open UTF-8 byte span in original file coordinates.
    pub(crate) span: ByteSpan,
    /// Whether this token is significant or trivia.
    pub(crate) significance: TokenSignificance,
}

/// Flat per-file syntax tree arena reused across files via `TomlTreeStorage`.
#[derive(Debug, Default)]
pub(crate) struct TomlTreeArena {
    /// All AST nodes for the current file (`TomlNodeId(0)` is always `Document`).
    pub(crate) nodes: Vec<AstNode>,
    /// Contiguous UTF-8 buffer holding decoded strings and key segments.
    pub(crate) decoded_text: String,
    /// Ordered lexical tokens and trivia when `TokenDemand::WithTokens` is active.
    pub(crate) tokens: Vec<StoredToken>,
}

/// Reusable worker-local scratch storage for TOML walks.
#[derive(Debug, Default)]
pub(crate) struct TomlTreeStorage {
    /// Reusable AST and token arena cleared between files.
    pub(crate) arena: TomlTreeArena,
    /// Reusable buffer of syntax-error spans across files.
    pub(crate) errors: Vec<ByteSpan>,
    /// Reusable temporary decode buffer for `toml_parser::Raw`.
    pub(crate) decode_buf: String,
    /// Reusable stack of open container node ids while streaming parser events.
    pub(crate) open_stack: Vec<TomlNodeId>,
}

/// Lazily constructed canonical dotted path table indexed by `TomlNodeId`.
#[derive(Debug, Default)]
pub(super) struct PathTable {
    /// Canonical dotted path for each node id (empty string for absent/root).
    pub(super) by_id: Box<[Box<str>]>,
}

/// Per-file parse outputs passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct TomlViewSpec<'ast> {
    /// Populated flat TOML syntax tree arena for this file.
    pub(super) arena: &'ast TomlTreeArena,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Exact bitset of lexical token kinds present when `demand == WithTokens`.
    pub(super) token_kinds: KindMask,
}

/// Input bundle constructing a borrowed `TomlTreeReader` for one parsed file.
pub(super) struct TomlTreeInput<'ast, I> {
    /// Populated flat TOML syntax tree arena for this file.
    pub(super) arena: &'ast TomlTreeArena,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Exact bitset of lexical token kinds present when `demand == WithTokens`.
    pub(super) token_kinds: KindMask,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `toml_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum TomlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one TOML file via `toml_parser`.
    Parse,
    /// Lazily scan TOML `#` comments on demand.
    Comments,
    /// Lazily compute canonical dotted `qualified_name` paths on demand.
    Paths,
}

impl From<TomlPoint> for PointName {
    fn from(point: TomlPoint) -> Self {
        match point {
            TomlPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            TomlPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TomlPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TomlPoint::Paths => concat!(module_path!(), stringify!(.), stringify!(paths)).into(),
        }
    }
}

/// Outcome of resolving a node-local TOML syntax property.
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind.
    Inapplicable,
    /// Numeric value overflowed or failed formatting.
    Overflow,
}

/// Header vs body parsing state for table sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TableHeaderPhase {
    /// Currently parsing the key inside `[...]` or `[[...]]`.
    Header,
    /// Parsing key-value entries outside a table header.
    Entries,
}
