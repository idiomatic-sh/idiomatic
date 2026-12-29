//! Nominal flat-arena types for the `html5gum_tree` HTML5 syntax-tree adapter.

use super::constants::{RETAIN_DIAG_CAP, RETAIN_NODE_CAP, RETAIN_SLAB_BYTES, RETAIN_TOKEN_CAP};
use crate::domain::tokens::types::Token;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SiblingEdges, TokenKindMasks, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName};

/// Borrowed UTF-8 HTML source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Dense 32-bit index into [`HtmlArena::nodes`], using `u32::MAX` as the absent sentinel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeIdx(pub(crate) u32);

impl NodeIdx {
    /// Sentinel denoting no node.
    pub(crate) const NONE: Self = Self(u32::MAX);

    /// Convert to a `usize` slice index, returning `Err(FactMiss::Inapplicable)` when absent.
    #[inline]
    pub(crate) fn index(self) -> Result<usize, FactMiss> {
        if self.0 == u32::MAX {
            Err(FactMiss::Inapplicable)
        } else {
            usize::try_from(self.0).map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "u32 conversion failure");
                FactMiss::Overflow
            })
        }
    }
}

/// Bit flag in [`TextRef::len_tagged`] indicating that bytes live in [`HtmlArena::slab`].
const SLAB_TAG_BIT: u32 = 1_u32 << 31_u32;

/// Compact 8-byte string slice referencing either the original source text or [`HtmlArena::slab`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextRef {
    /// Byte offset into either `source` or `slab`.
    start: u32,
    /// Byte length in the lower 31 bits; top bit set when stored in `slab`.
    len_tagged: u32,
}

impl TextRef {
    /// Empty string reference.
    pub(crate) const EMPTY: Self = Self {
        start: 0_u32,
        len_tagged: 0_u32,
    };

    /// Absent text reference sentinel.
    pub(crate) const ABSENT: Self = Self {
        start: u32::MAX,
        len_tagged: u32::MAX,
    };

    /// Construct a zero-copy slice pointing into `source`.
    #[inline]
    pub(crate) const fn from_source(start: u32, len: u32) -> Self {
        Self {
            start,
            len_tagged: len & !SLAB_TAG_BIT,
        }
    }

    /// Construct a slice pointing into [`HtmlArena::slab`].
    #[inline]
    pub(crate) const fn from_slab(start: u32, len: u32) -> Self {
        Self {
            start,
            len_tagged: (len & !SLAB_TAG_BIT) | SLAB_TAG_BIT,
        }
    }

    /// Whether this reference carries a present string value.
    #[inline]
    pub(crate) const fn is_present(self) -> bool {
        self.start != u32::MAX || self.len_tagged != u32::MAX
    }

    /// Resolve this reference against `(source, slab)`.
    #[inline]
    pub(crate) fn resolve<'a>(self, source: &'a str, slab: &'a str) -> Result<&'a str, FactMiss> {
        if !self.is_present() {
            return Err(FactMiss::Inapplicable);
        }
        let in_slab = (self.len_tagged & SLAB_TAG_BIT) != 0_u32;
        let len = usize::try_from(self.len_tagged & !SLAB_TAG_BIT).unwrap_or(0_usize);
        let start = usize::try_from(self.start).unwrap_or(0_usize);
        let end = start.saturating_add(len);
        let backing = if in_slab { slab } else { source };
        backing.get(start..end).ok_or(FactMiss::Inapplicable)
    }
}

/// Discriminant for nodes stored inside [`HtmlArena::nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum ArenaNodeKind {
    /// Document root (`document`).
    Document = 0_u8,
    /// Document type declaration (`document-type`).
    DocumentType = 1_u8,
    /// HTML, SVG, or `MathML` element (`element`).
    Element = 2_u8,
    /// Element attribute (`attribute`).
    Attribute = 3_u8,
    /// Character data text node (`text`).
    Text = 4_u8,
    /// Comment node (`comment`).
    Comment = 5_u8,
    /// Template content fragment (`document-fragment`).
    DocumentFragment = 6_u8,
}

/// HTML5/SVG/`MathML` namespace stored on elements and attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum HtmlNamespace {
    /// Standard HTML namespace (`html`).
    Html = 0_u8,
    /// SVG namespace (`svg`).
    Svg = 1_u8,
    /// `MathML` namespace (`mathml`).
    MathMl = 2_u8,
    /// `XLink` foreign attribute namespace (`xlink`).
    Xlink = 3_u8,
    /// XML foreign attribute namespace (`xml`).
    Xml = 4_u8,
    /// XMLNS foreign attribute namespace (`xmlns`).
    Xmlns = 5_u8,
}

/// HTML5 document quirks mode reported as `document`'s `StaticName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocumentMode {
    /// Standards mode (`"no-quirks"`).
    NoQuirks,
    /// Limited-quirks / almost-standards mode (`"limited-quirks"`).
    LimitedQuirks,
    /// Quirks mode (`"quirks"`).
    Quirks,
}

impl DocumentMode {
    /// Canonical string name matching HTML5 DOM conventions.
    #[inline]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::NoQuirks => "no-quirks",
            Self::LimitedQuirks => "limited-quirks",
            Self::Quirks => "quirks",
        }
    }
}

/// Attribute flag bit: attribute explicitly specifies a value (`=`).
pub(crate) const NODE_FLAG_HAS_VALUE: u8 = 1_u8 << 0_u32;
/// Attribute flag bit: attribute value was enclosed in `"` or `'`.
pub(crate) const NODE_FLAG_QUOTED: u8 = 1_u8 << 1_u32;
/// Attribute/text flag bit: raw source contained a character reference decoded into value.
pub(crate) const NODE_FLAG_ESCAPED: u8 = 1_u8 << 2_u32;
/// Attribute flag bit: attribute belongs to a foreign namespace (`xlink`, `xml`, `xmlns`).
pub(crate) const NODE_FLAG_FOREIGN_NS: u8 = 1_u8 << 3_u32;

/// Compact 40-byte flat-arena DOM node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArenaNode {
    /// AST node kind.
    pub(crate) kind: ArenaNodeKind,
    /// Element or attribute namespace.
    pub(crate) ns: HtmlNamespace,
    /// Packed node flags (`NODE_FLAG_*`).
    pub(crate) flags: u8,
    /// Byte length of foreign attribute prefix before `:` (0 when unprefixed).
    pub(crate) prefix_len: u8,
    /// Half-open original UTF-8 byte span (0..0 for implied nodes).
    pub(crate) span: ByteSpan,
    /// Local or prefixed name (`tag_name`, `attr.name`, `doctype.name`).
    pub(crate) name: TextRef,
    /// Value payload (`attr.value`, `text.data`, `comment.data`, `doctype.public_id`).
    pub(crate) value: TextRef,
    /// First child node index (attributes precede child nodes; template fragment last).
    pub(crate) first_child: NodeIdx,
    /// Last child node index for O(1) append.
    pub(crate) last_child: NodeIdx,
    /// Next sibling node index within the parent container.
    pub(crate) next_sibling: NodeIdx,
}

/// Opaque zero-copy `SyntaxTreeServicePort::Node` handle for flat-arena HTML5 DOM trees.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct HtmlNode {
    /// Dense index into [`HtmlArena::nodes`].
    pub(crate) idx: NodeIdx,
    /// Incoming structural field code from the parent production.
    pub(crate) field: FieldCode,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(crate) edges: SiblingEdges,
}

/// Compact Struct-of-Arrays buffer of lexical tokens (9 bytes/token).
#[derive(Debug)]
pub(crate) struct TokenBuffer {
    /// Half-open original UTF-8 byte spans in source order (8 bytes/token).
    pub(crate) spans: Vec<ByteSpan>,
    /// Packed `(TokenKind << 1) | significance_bit` metadata (1 byte/token).
    pub(crate) meta: Vec<u8>,
}

impl TokenBuffer {
    /// Pack a `Token` kind and `TokenSignificance` into a single byte.
    #[inline]
    pub(crate) const fn pack_meta(kind: Token, significance: TokenSignificance) -> u8 {
        let kind_code = match kind {
            Token::Doctype => 0_u8,
            Token::StartTag => 1_u8,
            Token::EndTag => 2_u8,
            Token::Comment => 3_u8,
            Token::Characters => 4_u8,
            Token::ErrorLex => 5_u8,
        };
        let sig_bit = match significance {
            TokenSignificance::Trivia => 0_u8,
            TokenSignificance::Significant => 1_u8,
        };
        (kind_code << 1_u32) | sig_bit
    }

    /// Unpack a single metadata byte into `(Token, TokenSignificance)`.
    #[inline]
    pub(crate) const fn unpack_meta(packed: u8) -> (Token, TokenSignificance) {
        let kind = match packed >> 1_u32 {
            0_u8 => Token::Doctype,
            1_u8 => Token::StartTag,
            2_u8 => Token::EndTag,
            3_u8 => Token::Comment,
            4_u8 => Token::Characters,
            _ => Token::ErrorLex,
        };
        let significance = if (packed & 1_u8) != 0_u8 {
            TokenSignificance::Significant
        } else {
            TokenSignificance::Trivia
        };
        (kind, significance)
    }

    /// Append one token span and its packed metadata.
    #[inline]
    pub(crate) fn push(&mut self, kind: Token, span: ByteSpan, significance: TokenSignificance) {
        self.spans.push(span);
        self.meta.push(Self::pack_meta(kind, significance));
    }

    /// Clear recorded tokens and release oversized backing buffers above `RETAIN_TOKEN_CAP`.
    pub(crate) fn clear_and_trim(&mut self) {
        self.spans.clear();
        self.meta.clear();
        if self.spans.capacity() > RETAIN_TOKEN_CAP {
            self.spans.shrink_to(RETAIN_TOKEN_CAP);
        }
        if self.meta.capacity() > RETAIN_TOKEN_CAP {
            self.meta.shrink_to(RETAIN_TOKEN_CAP);
        }
    }
}

/// Reusable flat-arena HTML5 document storage owned per worker thread.
#[derive(Debug)]
pub(crate) struct HtmlArena {
    /// Flat array of DOM nodes; index `0` is always the `Document` root.
    pub(crate) nodes: Vec<ArenaNode>,
    /// UTF-8 slab holding lowercased or entity-decoded text that differs from `source`.
    pub(crate) slab: String,
    /// Document quirks mode resolved during parsing.
    pub(crate) mode: DocumentMode,
    /// Recoverable HTML5 parse diagnostic spans recorded during parsing.
    pub(crate) diagnostics: Vec<ByteSpan>,
    /// Flat lexical token stream populated during the single parse pass.
    pub(crate) tokens: TokenBuffer,
    /// Exact token-kind presence and adjacency masks computed in the single parse pass.
    pub(crate) token_masks: TokenKindMasks,
}

impl HtmlArena {
    /// Construct an empty reusable arena with zero initial heap allocations.
    pub(crate) const fn new() -> Self {
        Self {
            nodes: Vec::new(),
            slab: String::new(),
            mode: DocumentMode::Quirks,
            diagnostics: Vec::new(),
            tokens: TokenBuffer {
                spans: Vec::new(),
                meta: Vec::new(),
            },
            token_masks: TokenKindMasks::UNSUPPORTED,
        }
    }

    /// Clear all per-file data and trim oversized backing buffers to bounded caps.
    pub(crate) fn clear_and_trim(&mut self) {
        self.nodes.clear();
        if self.nodes.capacity() > RETAIN_NODE_CAP {
            self.nodes.shrink_to(RETAIN_NODE_CAP);
        }
        self.slab.clear();
        if self.slab.capacity() > RETAIN_SLAB_BYTES {
            self.slab.shrink_to(RETAIN_SLAB_BYTES);
        }
        self.mode = DocumentMode::Quirks;
        self.diagnostics.clear();
        if self.diagnostics.capacity() > RETAIN_DIAG_CAP {
            self.diagnostics.shrink_to(RETAIN_DIAG_CAP);
        }
        self.tokens.clear_and_trim();
        self.token_masks = TokenKindMasks::UNSUPPORTED;
    }

    /// Append a node to the arena and return its dense index.
    #[inline]
    pub(crate) fn push_node(&mut self, node: ArenaNode) -> Result<NodeIdx, FactMiss> {
        let idx = u32::try_from(self.nodes.len()).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "node count exceeds u32");
            FactMiss::Overflow
        })?;
        if idx == u32::MAX {
            return Err(FactMiss::Overflow);
        }
        self.nodes.push(node);
        Ok(NodeIdx(idx))
    }

    /// Append `child` as the last child of `parent` in O(1).
    #[inline]
    pub(crate) fn append_child(&mut self, parent: NodeIdx, child: NodeIdx) {
        let Ok(p_idx) = parent.index() else {
            return;
        };
        let Some(prev_last) = self.nodes.get(p_idx).map(|node| node.last_child) else {
            return;
        };
        if prev_last == NodeIdx::NONE {
            if let Some(p_node) = self.nodes.get_mut(p_idx) {
                p_node.first_child = child;
                p_node.last_child = child;
            }
        } else {
            if let Ok(prev_idx) = prev_last.index()
                && let Some(prev_node) = self.nodes.get_mut(prev_idx)
            {
                prev_node.next_sibling = child;
            }
            if let Some(p_node) = self.nodes.get_mut(p_idx) {
                p_node.last_child = child;
            }
        }
    }

    /// Copy `text` into [`Self::slab`] and return its [`TextRef`].
    #[inline]
    pub(crate) fn intern_slab(&mut self, text: &str) -> TextRef {
        if text.is_empty() {
            return TextRef::EMPTY;
        }
        let Ok(start) = u32::try_from(self.slab.len()) else {
            return TextRef::EMPTY;
        };
        let Ok(len) = u32::try_from(text.len()) else {
            return TextRef::EMPTY;
        };
        if len >= SLAB_TAG_BIT {
            return TextRef::EMPTY;
        }
        self.slab.push_str(text);
        TextRef::from_slab(start, len)
    }

    /// Store `decoded` zero-copy from `source` when identical to `raw_slice`, otherwise in `slab`.
    #[inline]
    pub(crate) fn store_text(
        &mut self,
        source: &str,
        raw_start: usize,
        raw_end: usize,
        decoded: &str,
    ) -> TextRef {
        if decoded.is_empty() {
            return TextRef::EMPTY;
        }
        if let Some(raw) = source.get(raw_start..raw_end)
            && raw == decoded
            && let (Ok(start), Ok(len)) = (u32::try_from(raw_start), u32::try_from(raw.len()))
            && len < SLAB_TAG_BIT
        {
            return TextRef::from_source(start, len);
        }
        self.intern_slab(decoded)
    }
}

/// Reusable worker-local scratch storage for HTML5 walks.
#[derive(Debug)]
pub(crate) struct HtmlTreeStorage {
    /// Reusable flat-arena HTML5 document, slab, and lexical token buffer.
    pub(crate) arena: HtmlArena,
}

/// Borrowed parsed HTML5 document bundle passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct HtmlParseView<'ast> {
    /// Parsed flat-arena HTML5 document for this file.
    pub(super) arena: &'ast HtmlArena,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
}

/// Input bundle constructing a borrowed `HtmlTreeReader` for one parsed file.
pub(super) struct HtmlTreeInput<'ast, I> {
    /// Parsed flat-arena HTML5 document for this file.
    pub(super) arena: &'ast HtmlArena,
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `html5gum_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum HtmlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one HTML5 file via `html5gum` into the flat arena.
    Parse,
    /// Lazily collect DOM comments on demand.
    Comments,
    /// Lazily index HTML5 document-scoped `id` declarations and IDREF references.
    Bindings,
}

impl From<HtmlPoint> for PointName {
    fn from(point: HtmlPoint) -> Self {
        match point {
            HtmlPoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            HtmlPoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            HtmlPoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            HtmlPoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Outcome of resolving a node-local HTML5 syntax property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FactMiss {
    /// Property does not apply to this node kind.
    Inapplicable,
    /// Numeric or index value overflowed the target representation.
    Overflow,
}

/// Classification of a numeric HTML attribute value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HtmlNumberForm {
    /// Exact decimal integer literal.
    Integer,
    /// Floating-point decimal literal containing `.` or `e`/`E`.
    Float,
}

/// Parent link in `IdBindingTable::ancestors` for O(D) document-scoped ancestor storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ElementParent {
    /// Document root has no enclosing parent container.
    Root,
    /// Immediate enclosing container lives at `IdBindingTable::ancestors[idx]`.
    At(u32),
}

/// One DOM container entry in the parent-linked ancestor table.
#[derive(Clone, Copy)]
pub(super) struct AncestorEntry {
    /// Flat-arena DOM container node (`Document`, `Element`, or `DocumentFragment`).
    pub(super) node: HtmlNode,
    /// Link to this container's parent entry toward the document root.
    pub(super) parent: ElementParent,
}

/// Index into `IdBindingTable::decls` (or `Unbound` for dangling IDREF attributes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeclSlot {
    /// Referenced `id` has no declaration in this document.
    Unbound,
    /// Index of the deduplicated `IdDeclRecord` in `IdBindingTable::decls`.
    At(u32),
}

/// Deduplicated record for one distinct declared HTML `id` value.
pub(super) struct IdDeclRecord {
    /// First declared element carrying this `id`.
    pub(super) element: HtmlNode,
    /// Parent link into `IdBindingTable::ancestors` for on-demand ancestor chain resolution.
    pub(super) parent: ElementParent,
    /// Start byte offset of the first `id` attribute declaration.
    pub(super) decl_start: Offset,
    /// Resolution state in the document (`UniqueDeclaration` or `AlternativeDeclarations`).
    pub(super) state: BindingState,
    /// Total number of `id` declarations sharing this identifier in the document.
    pub(super) writes: i64,
    /// Total number of IDREF references targeting this identifier in the document.
    pub(super) reads: i64,
}

/// Compact per-attribute binding entry referencing `IdBindingTable::decls` without cloning ancestors.
#[derive(Clone, Copy, Debug)]
pub(super) struct AttrBinding {
    /// Whether this attribute declares an `id` or references one via an IDREF attribute.
    pub(super) access: BindingAccess,
    /// Target declaration slot in `IdBindingTable::decls`, or `DeclSlot::Unbound`.
    pub(super) decl: DeclSlot,
}

/// Lazily constructed HTML5 document-scoped `id` symbol table.
pub(super) struct IdBindingTable {
    /// Parent-linked container nodes (`O(N)` total memory regardless of nesting depth).
    pub(super) ancestors: Box<[AncestorEntry]>,
    /// Deduplicated `id` declaration records indexed by `DeclSlot::At`.
    pub(super) decls: Box<[IdDeclRecord]>,
    /// Lookup by dense attribute [`NodeIdx`].
    pub(super) by_attr: FxHashMap<NodeIdx, AttrBinding>,
}
