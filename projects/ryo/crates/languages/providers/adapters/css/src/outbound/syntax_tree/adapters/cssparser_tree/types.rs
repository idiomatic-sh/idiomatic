//! Plain data types for the zero-copy `cssparser` syntax-tree adapter.

use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeOperator, SyntaxToken};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, PointName};

/// Disjoint measurement points owned by the `cssparser` adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CssPoint {
    /// Per-worker parser storage allocation.
    Storage,
    /// Provider capability advertisement.
    Capabilities,
    /// Provider behavioral identity digest.
    ProviderIdentity,
    /// Stylesheet parsing with `cssparser`.
    Parse,
    /// Lazy lexical token extraction.
    Tokens,
    /// Lazy raw comment table extraction.
    Comments,
}

impl From<CssPoint> for PointName {
    fn from(point: CssPoint) -> Self {
        match point {
            CssPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            CssPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            CssPoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
            }
            CssPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            CssPoint::Tokens => concat!(module_path!(), stringify!(.), stringify!(tokens)).into(),
            CssPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
        }
    }
}

/// Borrowed UTF-8 CSS stylesheet text after any leading BOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CssSource<'a>(pub &'a str);

/// Borrowed CSS identifier, unit, or token slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CssSlice<'a>(pub &'a str);

/// Reusable contiguous decoded-name string buffer owned by worker storage.
#[derive(Debug)]
pub(crate) struct CssTextBuffer(pub String);

/// Reusable expression-key normalization scratch buffers retained across queries and files.
#[derive(Debug)]
pub(crate) struct ExprKeyScratch {
    /// Normalized expression-key UTF-8 buffer.
    pub(crate) buf: CssTextBuffer,
    /// Open-block closing delimiter stack for iterative normalization.
    pub(crate) delims: Vec<CloseDelim>,
}

/// Byte offset inside the BOM-stripped UTF-8 stylesheet slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SourcePos(pub usize);

/// Full byte length of the UTF-8 stylesheet including any leading BOM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceLen(pub usize);

/// Open-frame stack depth mark for balanced rule closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StackDepth(pub usize);

/// Byte offset inside `CssStorage::decoded_text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextBytePos(pub u32);

/// Dense index into `CssStorage::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenIndex(pub u32);

/// Exact signed 32-bit integer value decoded from a CSS numeric token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CssInt(pub i32);

/// Floating-point value decoded from a CSS numeric token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CssFloat(pub f64);

/// Closing delimiter character (`)`, `]`, or `}`) for normalized nested blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CloseDelim(pub char);

/// Zero-copy opaque handle identifying one node in `CssStorage::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CssNode(pub u32);

/// Optional dense node handle into `CssStorage::nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeLink {
    /// No linked node (root parent, leaf child, or boundary sibling).
    None,
    /// Dense handle into `CssStorage::nodes`.
    Node(CssNode),
}

/// Optional byte range inside `CssStorage::decoded_text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecodedRange {
    /// Node has no decoded static name.
    Absent,
    /// Half-open UTF-8 byte range inside `CssStorage::decoded_text`.
    Present {
        /// Inclusive byte start.
        start: TextBytePos,
        /// Exclusive byte end.
        end: TextBytePos,
    },
}

/// Dense range of direct lexical tokens in `CssStorage::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenRange {
    /// Inclusive start index in `CssStorage::tokens`.
    pub start: TokenIndex,
    /// Exclusive end index in `CssStorage::tokens`.
    pub end: TokenIndex,
}

/// Flat arena record for one CSS structural production.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CssNodeRecord {
    /// CSS Syntax Level 3 production kind.
    pub kind: Node,
    /// Incoming grammar role from parent (`FieldCode::NO_FIELD` at root).
    pub field: FieldCode,
    /// Half-open UTF-8 byte span in original file bytes (including BOM shift).
    pub span: ByteSpan,
    /// Direct operator token when present (`:` on declarations, `[`/`(`/ `{` on simple blocks).
    pub operator: NodeOperator,
    /// Optional decoded static name range inside `CssStorage::decoded_text`.
    pub name: DecodedRange,
    /// First direct child production.
    pub first_child: NodeLink,
    /// Last direct child production.
    pub last_child: NodeLink,
    /// Preceding sibling production in parent's child list.
    pub prev_sibling: NodeLink,
    /// Following sibling production in parent's child list.
    pub next_sibling: NodeLink,
}

/// Lazily materialized per-node direct lexical tokens and file token-kind mask.
#[derive(Debug)]
pub(super) struct LazyCssTokens {
    /// Contiguous direct tokens grouped by owner node index.
    pub tokens: Box<[SyntaxToken]>,
    /// Per-node slice ranges into `tokens`, indexed by `CssNode.0`.
    pub ranges: Box<[TokenRange]>,
    /// Exact bitset of lexical token kinds present in the stylesheet.
    pub token_kinds: KindMask,
}

/// How an open rule closes when `cssparser` finishes or recovers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenClosing {
    /// Close at the end of the last non-trivia component.
    AtContent,
    /// Close at the parser cursor position after the block delimiter.
    AtCursor,
}

/// Active production frame tracked on the parse stack.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenFrame {
    /// Node handle in `CssStorage::nodes`.
    pub node: CssNode,
    /// Node kind.
    pub kind: Node,
    /// Closing boundary mode.
    pub closing: OpenClosing,
}

/// Reusable worker-local parse arena retained across CSS files.
#[derive(Debug)]
pub(crate) struct CssStorage {
    /// Flat preorder node records for the current file.
    pub(crate) nodes: Vec<CssNodeRecord>,
    /// Decoded static names (`AtRule`, `Declaration`, `Function`) for the current file.
    pub(crate) decoded_text: CssTextBuffer,
    /// Scratch stack of currently open productions during parsing.
    pub(crate) open_stack: Vec<OpenFrame>,
    /// Syntax recovery diagnostic spans collected during parsing.
    pub(crate) diagnostics: Vec<ByteSpan>,
    /// Reusable pool of expression-key normalization scratch buffers (supports reentrant joins).
    pub(crate) expr_key_pool: Vec<ExprKeyScratch>,
}

/// Inputs bundled to construct a borrowed `CssTreeService` through `TreeSession`.
pub(super) struct CssTreeInput<'a, I> {
    /// Borrowed flat node records.
    pub nodes: &'a [CssNodeRecord],
    /// Borrowed decoded name buffer.
    pub decoded_text: CssSlice<'a>,
    /// Borrowed syntax diagnostic spans.
    pub diagnostics: &'a [ByteSpan],
    /// Borrowed reusable expression-key normalization scratch pool.
    pub expr_key_pool: &'a mut Vec<ExprKeyScratch>,
    /// Borrowed UTF-8 stylesheet text after optional BOM.
    pub source: CssSource<'a>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
    /// Exclusive worker instrumentation kit.
    pub instruments: &'a I,
}

/// Whether an at-rule block holds nested rules/declarations or component values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AtRuleBody {
    /// Rule/declaration list (`@media`, `@supports`, `@keyframes`, `@font-face`, etc.).
    Rules,
    /// Generic component values.
    Components,
}

/// Whether a declaration value contains a top-level `{}` block alongside other tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValueShape {
    /// Standard declaration value.
    Plain,
    /// Contains a top-level curly block beside other tokens.
    HoldsBlock,
}

/// How many CSS Syntax Level 3 tokens one `cssparser::Token` corresponds to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenPieces {
    /// One standard token.
    Whole,
    /// Two adjacent `<delim-token>`s (`~=`, `|=`, `^=`, `$=`, `*=`).
    TwoDelims,
}

/// Classification of one token encountered while walking CSS component values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComponentStep {
    /// Whitespace or comment trivia.
    Trivia,
    /// Opens a nested `Function` production.
    Function,
    /// Opens a nested `SimpleBlock` production.
    SimpleBlock,
    /// Malformed lexical error token (`bad-url`, `bad-string`, unmatched close delimiter).
    Broken,
    /// Preserved content token.
    Content,
}

/// Balanced leave action tracked on the preorder traversal stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameLeave {
    /// No `enter` callback was emitted for this ancestor.
    None,
    /// Call `visitor.leave(node)` when leaving this ancestor.
    Leave(CssNode),
    /// Restore `DescendStructuralOnly` depth and call `visitor.leave(node)` when leaving this ancestor.
    LeaveStructural(CssNode),
}

/// Explicit traversal stack frame for zero-allocation preorder walk over `CssNodeRecord`s.
#[derive(Clone, Copy, Debug)]
pub(super) struct WalkFrame {
    /// Next sibling node to visit after returning from this parent.
    pub next: NodeLink,
    /// Leave notification to emit when closing this parent.
    pub leave: FrameLeave,
}

/// Outcome of scanning a single-child field lookup.
#[derive(Clone, Copy, Debug)]
pub(super) enum SingleFieldMatch {
    /// No direct child matched the requested field.
    Absent,
    /// Exactly one direct child matched so far.
    Single(CssNode),
}

/// Local outcome when resolving an optional syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property does not apply to this node or token.
    Inapplicable,
}

/// Borrowed parsed stylesheet arena passed to `SyntaxTreeViewOutboundPort::view`.
pub(super) struct CssParseView<'a> {
    /// Flat preorder node records.
    pub nodes: &'a [CssNodeRecord],
    /// Decoded name buffer.
    pub decoded_text: CssSlice<'a>,
    /// Syntax recovery diagnostic spans.
    pub diagnostics: &'a [ByteSpan],
    /// Reusable pool of expression-key normalization scratch buffers.
    pub expr_key_pool: &'a mut Vec<ExprKeyScratch>,
    /// UTF-8 stylesheet text after optional BOM.
    pub source: CssSource<'a>,
    /// Optional leading BOM byte shift.
    pub bom: Offset,
}

/// Parsed parts of a CSS numeric literal (`Number`, `Dimension`, or `Percentage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NumericParts<'a> {
    /// Numeric slice without sign or unit (e.g. `10.25`, `.5`, `0`).
    pub digits: CssSlice<'a>,
    /// Whether the literal includes a decimal point or scientific exponent.
    pub has_float_syntax: Flag,
}
