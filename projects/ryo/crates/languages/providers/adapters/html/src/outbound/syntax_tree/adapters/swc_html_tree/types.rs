//! Nominal types for the zero-copy `swc_html_tree` syntax-tree adapter.

use super::constants::RETAIN_TOKEN_CAP;
use crate::domain::tokens::types::Token;
use core::hash::{Hash, Hasher};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::{SiblingEdges, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName};
use swc_common::Span;
use swc_html_ast::{Attribute, Comment, Document, DocumentFragment, DocumentType, Element, Text};

/// Borrowed UTF-8 HTML source slice (after optional BOM).
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceText<'a>(pub(super) &'a str);

/// Zero-copy borrowed handle into a live `swc_html_ast` node.
#[derive(Clone, Copy)]
pub(crate) enum HtmlInner<'ast> {
    /// Document root (`document`).
    Document(&'ast Document),
    /// Document type declaration (`document-type`).
    DocumentType(&'ast DocumentType),
    /// HTML, SVG, or `MathML` element (`element`).
    Element(&'ast Element),
    /// Element attribute (`attribute`).
    Attribute(&'ast Attribute),
    /// Character data text node (`text`).
    Text(&'ast Text),
    /// Comment node (`comment`).
    Comment(&'ast Comment),
    /// Template content fragment (`document-fragment`).
    DocumentFragment(&'ast DocumentFragment),
}

impl PartialEq for HtmlInner<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Document(_), Self::Document(_)) => true,
            (Self::DocumentType(lhs), Self::DocumentType(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (Self::Element(lhs), Self::Element(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (Self::Attribute(lhs), Self::Attribute(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (Self::Text(lhs), Self::Text(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (Self::Comment(lhs), Self::Comment(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (Self::DocumentFragment(lhs), Self::DocumentFragment(rhs)) => {
                lhs.span == rhs.span && (!lhs.span.is_dummy() || lhs == rhs)
            }
            (
                Self::Document(_),
                Self::DocumentType(_)
                | Self::Element(_)
                | Self::Attribute(_)
                | Self::Text(_)
                | Self::Comment(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::DocumentType(_),
                Self::Document(_)
                | Self::Element(_)
                | Self::Attribute(_)
                | Self::Text(_)
                | Self::Comment(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::Element(_),
                Self::Document(_)
                | Self::DocumentType(_)
                | Self::Attribute(_)
                | Self::Text(_)
                | Self::Comment(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::Attribute(_),
                Self::Document(_)
                | Self::DocumentType(_)
                | Self::Element(_)
                | Self::Text(_)
                | Self::Comment(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::Text(_),
                Self::Document(_)
                | Self::DocumentType(_)
                | Self::Element(_)
                | Self::Attribute(_)
                | Self::Comment(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::Comment(_),
                Self::Document(_)
                | Self::DocumentType(_)
                | Self::Element(_)
                | Self::Attribute(_)
                | Self::Text(_)
                | Self::DocumentFragment(_),
            )
            | (
                Self::DocumentFragment(_),
                Self::Document(_)
                | Self::DocumentType(_)
                | Self::Element(_)
                | Self::Attribute(_)
                | Self::Text(_)
                | Self::Comment(_),
            ) => false,
        }
    }
}

impl Eq for HtmlInner<'_> {}
impl Hash for HtmlInner<'_> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        core::mem::discriminant(self).hash(state);
        match self {
            Self::Document(_) => {}
            Self::DocumentType(node) => node.span.hash(state),
            Self::Element(node) => node.span.hash(state),
            Self::Attribute(node) => node.span.hash(state),
            Self::Text(node) => node.span.hash(state),
            Self::Comment(node) => node.span.hash(state),
            Self::DocumentFragment(node) => node.span.hash(state),
        }
    }
}

/// Opaque zero-copy `SyntaxTreeServicePort::Node` handle for HTML5 DOM trees.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct HtmlNode<'ast> {
    /// Borrowed reference into the live `swc_html_ast::Document`.
    pub(crate) inner: HtmlInner<'ast>,
    /// Incoming structural field code from the parent production.
    pub(crate) field: FieldCode,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(crate) edges: SiblingEdges,
}

/// Compact Struct-of-Arrays buffer of lexical tokens (9 bytes/token vs 12 bytes `AoS`).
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
    pub(super) const fn pack_meta(kind: Token, significance: TokenSignificance) -> u8 {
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
    pub(super) const fn unpack_meta(packed: u8) -> (Token, TokenSignificance) {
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
    pub(super) fn push(&mut self, kind: Token, span: ByteSpan, significance: TokenSignificance) {
        self.spans.push(span);
        self.meta.push(Self::pack_meta(kind, significance));
    }

    /// Clear recorded tokens and release oversized backing buffers above `RETAIN_TOKEN_CAP`.
    pub(super) fn clear_and_trim(&mut self) {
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

/// Closed result of mapping an `swc_html_ast::Token` to a lexical `Token`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NativeTokenKind {
    /// Emitted lexical token.
    Token(Token),
    /// End-of-file sentinel carrying no source bytes.
    Eof,
}

/// Reusable worker-local scratch storage for HTML5 walks.
#[derive(Debug)]
pub(crate) struct HtmlTreeStorage {
    /// Reusable compact buffer of lexical tokens populated lazily on `tokens(...)` demand.
    pub(crate) tokens: TokenBuffer,
}

/// Borrowed parsed HTML5 document bundle passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct HtmlParseView<'ast> {
    /// Parsed `swc_html_ast::Document` for this file.
    pub(super) document: &'ast Document,
    /// Reusable worker-local token buffer populated lazily if `tokens(...)` is queried.
    pub(super) tokens: &'ast mut TokenBuffer,
    /// Recoverable parser error spans recorded during parsing.
    pub(super) diagnostics: &'ast [ByteSpan],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
}

/// Input bundle constructing a borrowed `HtmlTreeReader` for one parsed file.
pub(super) struct HtmlTreeInput<'ast, I> {
    /// Parsed `swc_html_ast::Document` for this file.
    pub(super) document: &'ast Document,
    /// Reusable worker-local token buffer populated lazily if `tokens(...)` is queried.
    pub(super) tokens: &'ast mut TokenBuffer,
    /// Recoverable parser error spans recorded during parsing.
    pub(super) diagnostics: &'ast [ByteSpan],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Worker instrumentation kit.
    pub(super) instruments: &'ast I,
}

/// Exclusive measurement points owned by `swc_html_tree`.
#[derive(Clone, Copy, Debug)]
pub(super) enum HtmlPoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one HTML5 file via `swc_html_parser`.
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
#[derive(Clone, Copy, Debug)]
pub(super) enum FactMiss {
    /// Property does not apply to this node kind.
    Inapplicable,
    /// Numeric value overflowed the target integer representation.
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
pub(super) struct AncestorEntry<'ast> {
    /// Borrowed DOM container node (`Document`, `Element`, or `DocumentFragment`).
    pub(super) node: HtmlNode<'ast>,
    /// Link to this container's parent entry toward the document root.
    pub(super) parent: ElementParent,
}

/// Value-based attribute key handling duplicated spans from HTML5 formatting reconstruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct AttrKey<'ast> {
    /// Source span of the attribute.
    pub(super) span: Span,
    /// Attribute local name (`"id"`, `"for"`, `"aria-activedescendant"`, etc.).
    pub(super) name: &'ast str,
    /// Non-empty attribute value.
    pub(super) value: &'ast str,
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
pub(super) struct IdDeclRecord<'ast> {
    /// First declared element carrying this `id`.
    pub(super) element: HtmlNode<'ast>,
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
pub(super) struct IdBindingTable<'ast> {
    /// Parent-linked container nodes (`O(N)` total memory regardless of nesting depth).
    pub(super) ancestors: Box<[AncestorEntry<'ast>]>,
    /// Deduplicated `id` declaration records indexed by `DeclSlot::At`.
    pub(super) decls: Box<[IdDeclRecord<'ast>]>,
    /// Lookup by attribute key `(span, name, value)` preserving first binding on duplicate spans.
    pub(super) by_attr: FxHashMap<AttrKey<'ast>, AttrBinding>,
}
