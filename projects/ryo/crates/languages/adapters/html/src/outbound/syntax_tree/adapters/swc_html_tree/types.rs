//! Nominal types for the zero-copy `swc_html_tree` syntax-tree adapter.

use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SiblingEdges, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Offset, PointName, TokenDemand};
use std::collections::HashMap;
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

/// Opaque zero-copy `SyntaxTreeServicePort::Node` handle for HTML5 DOM trees.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct HtmlNode<'ast> {
    /// Borrowed reference into the live `swc_html_ast::Document`.
    pub(crate) inner: HtmlInner<'ast>,
    /// Incoming structural field code from the parent production.
    pub(crate) field: FieldCode,
    /// Precomputed O(1) sibling boundary edges within the parent container.
    pub(crate) edges: SiblingEdges,
}

/// One compact recorded lexical token produced by `swc_html_parser::lexer::Lexer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordedToken {
    /// Vocabulary token kind.
    pub(crate) kind: Token,
    /// Half-open original UTF-8 byte span in file coordinates (including BOM).
    pub(crate) span: ByteSpan,
    /// Whether this token is significant or trivia.
    pub(crate) significance: TokenSignificance,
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
#[derive(Debug, Default)]
pub(crate) struct HtmlTreeStorage {
    /// Reusable buffer of lexical tokens when `TokenDemand::WithTokens` is requested.
    pub(crate) tokens: Vec<RecordedToken>,
}

/// Borrowed parsed HTML5 document bundle passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct HtmlParseView<'ast> {
    /// Parsed `swc_html_ast::Document` for this file.
    pub(super) document: &'ast Document,
    /// Recorded lexical tokens in source order (empty when `NodesOnly`).
    pub(super) tokens: &'ast [RecordedToken],
    /// Recoverable parser error spans recorded during parsing.
    pub(super) diagnostics: &'ast [ByteSpan],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Exact bitset of lexical token kinds present when `demand == WithTokens`.
    pub(super) token_kinds: KindMask,
}

/// Input bundle constructing a borrowed `HtmlTreeReader` for one parsed file.
pub(super) struct HtmlTreeInput<'ast, I> {
    /// Parsed `swc_html_ast::Document` for this file.
    pub(super) document: &'ast Document,
    /// Recorded lexical tokens in source order (empty when `NodesOnly`).
    pub(super) tokens: &'ast [RecordedToken],
    /// Recoverable parser error spans recorded during parsing.
    pub(super) diagnostics: &'ast [ByteSpan],
    /// Validated UTF-8 source slice (after optional BOM).
    pub(super) source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Total source length in bytes (including BOM).
    pub(super) source_len: Offset,
    /// Caller's lexical token demand.
    pub(super) demand: TokenDemand,
    /// Exact bitset of lexical token kinds present when `demand == WithTokens`.
    pub(super) token_kinds: KindMask,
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
            HtmlPoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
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

/// Optional target element for an HTML5 document-scoped `id` binding.
#[derive(Clone)]
pub(super) enum TargetElement<'ast> {
    /// Referenced `id` has no declaration in this document.
    Absent,
    /// First declared element carrying the matching `id` and its root-to-parent ancestor chain.
    Found {
        /// Target `Element` node holding the declared `id`.
        element: HtmlNode<'ast>,
        /// Ancestor chain from `Document` root down to the target element's immediate parent.
        ancestors: Box<[HtmlNode<'ast>]>,
        /// Byte start offset of the first `id` attribute declaration.
        decl_start: Offset,
    },
}

/// Document-scoped HTML5 `id` binding entry for one `Attribute` pointer.
#[derive(Clone)]
pub(super) struct AttrBinding<'ast> {
    /// Whether this attribute declares an `id` or references one via an IDREF attribute.
    pub(super) access: BindingAccess,
    /// Resolution state in the document (`Unbound`, `UniqueDeclaration`, `AlternativeDeclarations`).
    pub(super) state: BindingState,
    /// Total number of `id` declarations sharing this identifier in the document.
    pub(super) writes: i64,
    /// Total number of IDREF references targeting this identifier in the document.
    pub(super) reads: i64,
    /// Resolved target element and declaration start offset when bound.
    pub(super) target: TargetElement<'ast>,
}

/// Lazily constructed HTML5 document-scoped `id` symbol table.
#[derive(Default)]
pub(super) struct IdBindingTable<'ast> {
    /// Lookup by unique source `Span` of each parsed `Attribute`.
    pub(super) by_attr: HashMap<Span, AttrBinding<'ast>>,
}
