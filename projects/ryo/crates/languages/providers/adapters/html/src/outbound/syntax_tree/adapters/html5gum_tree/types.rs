//! Pure plain data types for the `html5gum_tree` HTML5 syntax-tree adapter.

use crate::domain::tokens::types::Token;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SiblingEdges, TokenKindMasks, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName};

/// Borrowed UTF-8 HTML source slice (after optional BOM).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Borrowed UTF-8 HTML identifier, tag name, attribute name, or text slice.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HtmlSlice<'a>(pub(crate) &'a str);

/// Reusable UTF-8 string buffer (slab or canonical expression-key scratch).
#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct HtmlTextBuffer(pub(crate) String);

/// Byte offset inside `SourceText` or `HtmlArena::slab`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HtmlBytePos(pub(crate) usize);

/// Packed 32-bit byte offset stored in `TextRef`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HtmlSlabStart(pub(crate) u32);

/// Packed 31-bit byte length plus top slab-tag bit stored in `TextRef`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TaggedLen(pub(crate) u32);

/// Packed `NODE_FLAG_*` bitset stored on an `ArenaNode`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeFlags(pub(crate) u8);

/// Byte length of a foreign attribute namespace prefix before `:` (0 when unprefixed).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PrefixLen(pub(crate) u8);

/// Packed `(TokenKind << 1) | significance_bit` byte stored in `TokenBuffer`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackedTokenMeta(pub(crate) u8);

/// Unpacked token kind and significance decoded from `PackedTokenMeta`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnpackedTokenMeta {
    /// Lexical HTML5 token kind.
    pub(crate) kind: Token,
    /// Trivia vs significant token classification.
    pub(crate) significance: TokenSignificance,
}

/// Foreign attribute namespace classification paired with its prefix byte length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ForeignAttrNs {
    /// Resolved attribute namespace.
    pub(super) ns: HtmlNamespace,
    /// Prefix byte length before `:` (0 when unprefixed).
    pub(super) prefix_len: PrefixLen,
}

/// Dense 32-bit index into `HtmlArena::nodes`, using `NODE_IDX_NONE` as the absent sentinel.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeIdx(pub(crate) u32);

/// Validated `usize` slice position into `HtmlArena::nodes`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeSlot(pub(crate) usize);

/// Reusable parser byte scratch buffer avoiding bare integer vectors in parser state.
#[repr(transparent)]
#[derive(Debug)]
pub(super) struct ByteBuf(pub(super) Vec<u8>);

/// Borrowed raw byte slice forwarded from `html5gum::Emitter` callbacks into `HtmlTreeBuilder`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(super) struct HtmlByteSlice<'a>(pub(super) &'a [u8]);

/// Child count or sibling position inside an arena node's child list.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChildCount(pub(crate) usize);

/// Open-element stack depth or target pop index during tree construction.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StackDepth(pub(super) usize);

/// Declaration/reference count stored in `IdDeclRecord` and `IdDeclEntry`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BindingCount(pub(super) i64);

/// Dense index into `IdBindingTable::ancestors`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AncestorIdx(pub(super) u32);

/// Dense index into `IdBindingTable::decls`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DeclIdx(pub(super) u32);

/// Index into `BindingCollector::decl_entries`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DeclEntryIdx(pub(super) usize);

/// Compact 8-byte string slice referencing either the original source text or `HtmlArena::slab`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TextRef {
    /// Byte offset into either `source` or `slab`.
    pub(crate) start: HtmlSlabStart,
    /// Byte length in the lower 31 bits; top bit set when stored in `slab`.
    pub(crate) len_tagged: TaggedLen,
}

/// Discriminant for nodes stored inside `HtmlArena::nodes`.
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

/// HTML5 document quirks kind reported as `document`'s `StaticName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HtmlQuirksKind {
    /// Standards mode (`"no-quirks"`).
    NoQuirks,
    /// Limited-quirks / almost-standards mode (`"limited-quirks"`).
    LimitedQuirks,
    /// Quirks mode (`"quirks"`).
    Quirks,
}

/// Closed classification of an HTML5 / WAI-ARIA IDREF attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IdRefKind {
    /// Attribute does not reference HTML element `id`s.
    None,
    /// Attribute references a single element `id`.
    Single,
    /// Attribute references a whitespace-separated list of element `id`s.
    List,
}

/// Closed scope-closing rule selected for an incoming HTML start tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImplicitCloseRule {
    /// Close open `<p>` within default button/table/template scope.
    Paragraph,
    /// Close open `<li>` within list/template scope.
    ListItem,
    /// Close open `<dd>`/`<dt>` within `<dl>`/`<template>` scope.
    DefTerm,
    /// Close open `<option>` within `<select>`/`<optgroup>`/`<template>` scope.
    SelectOption,
    /// Close open `<option>`/`<optgroup>` within `<select>`/`<template>` scope.
    SelectOptgroup,
    /// Close open `<rp>`/`<rt>` within `<ruby>`/`<template>` scope.
    RubyText,
    /// Close open `<td>`/`<th>` within `<tr>`/`<table>`/`<template>` scope.
    TableCell,
    /// Close open `<td>`/`<th>`/`<tr>` within table section/table/template scope.
    TableRow,
    /// Close open cells/rows/sections within `<table>`/`<template>` scope.
    TableSection,
    /// Close open `<colgroup>` within `<table>`/`<template>` scope.
    TableColgroup,
    /// Close open table descendants/caption within `<table>`/`<template>` scope.
    TableCaption,
}

/// Optional secondary implicit close rule triggered by an opening HTML tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SecondaryCloseRule {
    /// No secondary implicit close rule applies.
    None,
    /// Apply the indicated scope-closing rule.
    Rule(ImplicitCloseRule),
}

/// Classification of an open ancestor tag during scoped implicit closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CloseTagMatch {
    /// Pop open elements down to this ancestor.
    Target,
    /// Stop searching without popping.
    Stop,
    /// Keep scanning up the open-element stack.
    Continue,
}

/// Compact 40-byte flat-arena DOM node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArenaNode {
    /// AST node kind.
    pub(crate) kind: ArenaNodeKind,
    /// Element or attribute namespace.
    pub(crate) ns: HtmlNamespace,
    /// Packed node flags (`NODE_FLAG_*`).
    pub(crate) flags: NodeFlags,
    /// Byte length of foreign attribute prefix before `:` (0 when unprefixed).
    pub(crate) prefix_len: PrefixLen,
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
    /// Dense index into `HtmlArena::nodes`.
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
    pub(crate) meta: Vec<PackedTokenMeta>,
}

/// Reusable scratch buffers for `direct_tokens` gap projection.
#[derive(Debug)]
pub(super) struct DirectTokenScratch {
    /// Collected child spans to subtract from the owner span.
    pub(super) child_spans: Vec<ByteSpan>,
    /// Iterative worklist for recursing through zero-span implied wrappers.
    pub(super) pending: Vec<NodeIdx>,
}

/// Reusable flat-arena HTML5 document storage owned per worker thread.
#[derive(Debug)]
pub(crate) struct HtmlArena {
    /// Flat array of DOM nodes; index `0` is always the `Document` root.
    pub(crate) nodes: Vec<ArenaNode>,
    /// UTF-8 slab holding lowercased or entity-decoded text that differs from `source`.
    pub(crate) slab: HtmlTextBuffer,
    /// Document quirks kind resolved during parsing.
    pub(crate) mode: HtmlQuirksKind,
    /// Recoverable HTML5 parse diagnostic spans recorded during parsing.
    pub(crate) diagnostics: Vec<ByteSpan>,
    /// Flat lexical token stream populated during the single parse pass.
    pub(crate) tokens: TokenBuffer,
    /// Exact token-kind presence and adjacency masks computed in the single parse pass.
    pub(crate) token_masks: TokenKindMasks,
}

/// Reusable worker-local scratch storage for HTML5 walks.
#[derive(Debug)]
pub(crate) struct HtmlTreeStorage {
    /// Reusable flat-arena HTML5 document, slab, and lexical token buffer.
    pub(crate) arena: HtmlArena,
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
    /// Report immutable provider capabilities.
    Capabilities,
    /// Report behavioral provider identity digest.
    ProviderIdentity,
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
            HtmlPoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            HtmlPoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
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

/// Optional public or system identifier on a `<!DOCTYPE ...>` declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DoctypeIdent<'a> {
    /// Identifier was omitted in the declaration.
    Absent,
    /// Identifier text was explicitly present.
    Present(HtmlSlice<'a>),
}

/// Whether `html5gum` set the DOCTYPE force-quirks flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DoctypeQuirkForce {
    /// Normal DOCTYPE evaluation.
    Normal,
    /// Force quirks mode unconditionally.
    Forced,
}

/// Outcome of adjusting a lowercased SVG tag name to its canonical camelCase spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SvgTagName {
    /// Lowercased spelling is already canonical.
    Unchanged,
    /// Canonical camelCase SVG element name.
    Adjusted(HtmlSlice<'static>),
}

/// Parent link in `IdBindingTable::ancestors` for O(D) document-scoped ancestor storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ElementParent {
    /// Document root has no enclosing parent container.
    Root,
    /// Immediate enclosing container lives at `IdBindingTable::ancestors[idx]`.
    At(AncestorIdx),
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
    At(DeclIdx),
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
    pub(super) writes: BindingCount,
    /// Total number of IDREF references targeting this identifier in the document.
    pub(super) reads: BindingCount,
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
    /// Lookup by dense attribute `NodeIdx`.
    pub(super) by_attr: FxHashMap<NodeIdx, AttrBinding>,
}
