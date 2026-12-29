//! Pure Rowan child-context, traversal metadata, boundary-guard, and scratch-reset helpers.

use super::super::constants::{
    BOM, FRONTMATTER_FENCE, POINT_BINDINGS, POINT_BUILD_GREEN, POINT_COMMENTS, POINT_DIRECTIVES,
    POINT_LEX, POINT_PARSE, POINT_STORAGE, REPAIRED_SOFT_CAP, SHEBANG_PREFIX,
};
use super::super::schemas;
use super::super::types::{
    FrameLeave, FrontmatterBoundary, GreenView, NodePosition, ParentShape, QualifiedSpanKey,
    QualifiedText, RaNode, RaTreeStorage, SeparatorIndex,
};
use super::{decorations, expressions, literals, qualified};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::fields::types::SiblingContext;
use crate::domain::labels::types::{Closing, Field, Following, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, LexemeText};
use core::cell::OnceCell;
use ra_ap_parser::{LexedStr, Output, StrStep};
use ra_ap_syntax::{NodeOrToken, Parse, SyntaxKind, SyntaxNode, SyntaxTreeBuilder, TextSize};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, KindMask, NodeFacts, SiblingEdges,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, Flag, KindBits, Offset, PointName, SyntaxProperty,
};
use std::borrow::Cow;

/// Measurement points owned by `ra_tree`.
pub(in super::super) enum RaTreePoint {
    /// Allocate worker-local storage.
    Storage,
    /// Lex source bytes via `ra_ap_parser::LexedStr`.
    Lex,
    /// Parse grammar events via `ra_ap_parser::TopEntryPoint`.
    Parse,
    /// Construct immutable Rowan `GreenNode` without `RedNode` shadow copies.
    BuildGreen,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily resolve intra-file lexical scopes and binding facts on demand.
    Bindings,
    /// Extract scoped lint directives from candidate attributes.
    Directives,
}

impl From<RaTreePoint> for PointName {
    fn from(point: RaTreePoint) -> Self {
        match point {
            RaTreePoint::Storage => POINT_STORAGE.into(),
            RaTreePoint::Lex => POINT_LEX.into(),
            RaTreePoint::Parse => POINT_PARSE.into(),
            RaTreePoint::BuildGreen => POINT_BUILD_GREEN.into(),
            RaTreePoint::Comments => POINT_COMMENTS.into(),
            RaTreePoint::Bindings => POINT_BINDINGS.into(),
            RaTreePoint::Directives => POINT_DIRECTIVES.into(),
        }
    }
}

/// Visit handle paired with its materialized `NodeFacts`.
pub(in super::super) struct ChildVisit<'ast> {
    /// Zero-copy handle to the visited child node.
    pub node: RaNode<'ast>,
    /// Structural facts for the visited child node.
    pub facts: NodeFacts,
}

/// Inputs bundled to construct a visited child `RaNode` and `NodeFacts`.
#[derive(Clone, Copy)]
pub(in super::super) struct ChildVisitInput<'ast> {
    /// Borrowed child green node.
    pub green: GreenView<'ast>,
    /// Raw child `SyntaxKind`.
    pub raw_child: SyntaxKind,
    /// Mapped child `Kind`.
    pub child_kind: Kind,
    /// Mapped child `KindBits`.
    pub kind_bits: KindBits,
    /// Mapped parent `Kind`.
    pub parent_kind: Kind,
    /// Contextual parent shape.
    pub shape: ParentShape,
    /// Direct child production ordinal.
    pub ordinal: ChildOrdinal,
    /// Prior non-attribute child presence.
    pub prior: Precedence,
    /// Prior token-tree child presence.
    pub trees: Precedence,
    /// Sibling boundary edges.
    pub sib_edges: SiblingEdges,
    /// Exact byte span of the child production.
    pub span: ByteSpan,
}

/// Per-level traversal metadata paired with Rowan's forward child iterator.
pub(in super::super) struct WalkFrameMeta<'ast> {
    /// Mapped parent `Kind`.
    parent_kind: Kind,
    /// Contextual parent shape.
    shape: ParentShape,
    /// Current byte cursor across direct children.
    cursor: Offset,
    /// Next direct child production ordinal.
    node_index: ChildOrdinal,
    /// Current Rowan element index.
    green_idx: Count,
    /// Total Rowan children in this parent.
    total_green: Count,
    /// Whether a prior non-attribute child was seen.
    prior: Precedence,
    /// Whether a prior token-tree child was seen.
    trees: Precedence,
    /// Optional `leave` notification on frame exit.
    leave: FrameLeave<'ast>,
}

/// Cursor and element index captured before advancing past one Rowan child.
#[derive(Clone, Copy)]
pub(in super::super) struct ChildPosition {
    /// Byte offset where the child starts.
    cursor: Offset,
    /// Rowan child index inside the parent.
    green_idx: Count,
}

impl ChildPosition {
    /// Starting byte offset of this child.
    #[inline]
    pub(in super::super) const fn cursor(self) -> Offset {
        self.cursor
    }
}

impl<'ast> WalkFrameMeta<'ast> {
    /// Build a fresh frame metadata record for descending into `green`.
    #[inline]
    pub(in super::super) fn enter(
        green: GreenView<'ast>,
        raw: SyntaxKind,
        kind: Kind,
        cursor: Offset,
        total_green: Count,
        leave: FrameLeave<'ast>,
    ) -> Self {
        Self {
            parent_kind: kind,
            shape: parent_shape(green, raw),
            cursor,
            node_index: ChildOrdinal::from(0_u32),
            green_idx: Count::from(0_usize),
            total_green,
            prior: Precedence::Alone,
            trees: Precedence::Alone,
            leave,
        }
    }

    /// Consume the frame metadata and return its exit `FrameLeave`.
    #[inline]
    pub(in super::super) fn into_leave(self) -> FrameLeave<'ast> {
        self.leave
    }

    /// Capture the current child position and advance byte cursor and Rowan element index.
    #[inline]
    pub(in super::super) fn advance_child(&mut self, child_len: Offset) -> ChildPosition {
        let pos = ChildPosition {
            cursor: self.cursor,
            green_idx: self.green_idx,
        };
        self.cursor = Offset::from(u32::from(self.cursor).saturating_add(u32::from(child_len)));
        self.green_idx = Count::from(usize::from(self.green_idx) + 1);
        pos
    }

    /// Advance sibling metadata for one child node and return its `ChildVisitInput`.
    #[inline]
    pub(in super::super) fn next_child_input(
        &mut self,
        green: GreenView<'ast>,
        position: ChildPosition,
        child_len: Offset,
    ) -> ChildVisitInput<'ast> {
        let ordinal = self.node_index;
        let prior = self.prior;
        let trees = self.trees;
        let raw_child = schemas::raw_kind(green.0.kind().0);
        let child_kind = schemas::kind_of(raw_child);
        self.node_index = ChildOrdinal::from(u32::from(ordinal) + 1);
        if child_kind != Kind::Node(Node::Attr) {
            self.prior = Precedence::Preceded;
        }
        if child_kind == Kind::Node(Node::TokenTree) {
            self.trees = Precedence::Preceded;
        }
        ChildVisitInput {
            green,
            raw_child,
            child_kind,
            kind_bits: syntax_types::kind_bits(child_kind),
            parent_kind: self.parent_kind,
            shape: self.shape,
            ordinal,
            prior,
            trees,
            sib_edges: sibling_edges_for(position.green_idx, self.total_green),
            span: ByteSpan {
                start: position.cursor,
                end: Offset::from(u32::from(position.cursor).saturating_add(u32::from(child_len))),
            },
        }
    }
}

/// Immutable capability contract for the Rust `ra_ap_syntax` adapter.
pub(in super::super) fn capabilities(fields: &impl FieldsServicePort) -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::StaticName)
        .without(SyntaxProperty::BindingTarget)
        .without(SyntaxProperty::ConstantKey)
        .without(SyntaxProperty::FlowReachable)
        .without(SyntaxProperty::FlowImplicitReturn)
        .without(SyntaxProperty::FlowPath)
        .without(SyntaxProperty::PatternStatus)
        .without(SyntaxProperty::PatternFlags)
        .without(SyntaxProperty::PatternCharacter)
        .without(SyntaxProperty::PatternClass)
        .without(SyntaxProperty::PatternReference)
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue);
    let token_properties = [
        SyntaxProperty::NumericValue,
        SyntaxProperty::NumericOrder,
        SyntaxProperty::NumericDigits,
        SyntaxProperty::NumericSuffix,
        SyntaxProperty::NumericRadix,
        SyntaxProperty::NumericFloat,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::StringRaw,
        SyntaxProperty::StringEscaped,
    ]
    .into_iter()
    .collect();
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    for field in [
        Field::Attrs,
        Field::Items,
        Field::Statements,
        Field::Fields,
        Field::Variants,
        Field::Params,
        Field::Args,
        Field::Arms,
        Field::Bounds,
        Field::Predicates,
        Field::UseTree,
    ] {
        multi_valued_fields.insert(fields.field_bits(field));
    }
    ProviderCapabilities {
        supported_properties,
        token_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::HexUnicodeOrLineJoin,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Supported,
    }
}

/// Dispatch a non-file-wide `SyntaxProperty` fact directly on one borrowed green node.
pub(in super::super) fn dispatch_node_fact(
    green: GreenView<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::ExpressionKey => {
            Ok(expressions::expression_key(green).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            Ok(expressions::expression_pure(green).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => {
            Ok(decorations::decoration_fact(green, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericValue
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(literals::expression_fact(green, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
    }
}

/// Scan contextual parent child count and first separator ordinal once per contextual parent.
#[inline]
pub(in super::super) fn parent_shape(green: GreenView<'_>, raw_parent: SyntaxKind) -> ParentShape {
    if schemas::is_contextual_parent(raw_parent) == Flag::Lowered {
        return ParentShape {
            total_nodes: ChildOrdinal::from(0_u32),
            separator: SeparatorIndex::Absent,
        };
    }
    let mut nodes = 0_u32;
    let mut separator = SeparatorIndex::Absent;
    for child in green.0.children() {
        match child {
            NodeOrToken::Node(_) => nodes += 1,
            NodeOrToken::Token(tok) => {
                let tok_kind = schemas::raw_kind(tok.kind().0);
                if separator == SeparatorIndex::Absent
                    && matches!(
                        (raw_parent, tok_kind),
                        (SyntaxKind::IF_EXPR, SyntaxKind::ELSE_KW)
                            | (SyntaxKind::IMPL, SyntaxKind::FOR_KW)
                            | (
                                SyntaxKind::RANGE_EXPR | SyntaxKind::RANGE_PAT,
                                SyntaxKind::DOT2 | SyntaxKind::DOT2EQ
                            )
                    )
                {
                    separator = SeparatorIndex::At(ChildOrdinal::from(nodes));
                }
            }
        }
    }
    ParentShape {
        total_nodes: ChildOrdinal::from(nodes),
        separator,
    }
}

/// Compute closing/separator sibling context for one child ordinal under `shape`.
#[inline]
pub(in super::super) fn sibling_context(
    shape: ParentShape,
    ordinal: ChildOrdinal,
    prior: Precedence,
    trees: Precedence,
) -> SiblingContext {
    let index = u32::from(ordinal);
    let total = u32::from(shape.total_nodes);
    let closing = if total > 0 && index + 1 == total {
        Closing::Last
    } else {
        Closing::NotLast
    };
    let separator = match shape.separator {
        SeparatorIndex::Absent => Following::Unseparated,
        SeparatorIndex::At(at) if index < u32::from(at) => Following::Before,
        SeparatorIndex::At(_) => Following::After,
    };
    SiblingContext {
        prior,
        trees,
        closing,
        separator,
    }
}

/// Compute sibling boundary edges from an element's index and total parent child count.
#[inline]
pub(in super::super) fn sibling_edges_for(index: Count, total: Count) -> SiblingEdges {
    let at = usize::from(index);
    let len = usize::from(total);
    match (at == 0, at + 1 == len) {
        (true, true) => SiblingEdges::Neither,
        (true, false) => SiblingEdges::NoPrev,
        (false, true) => SiblingEdges::NoNext,
        (false, false) => SiblingEdges::Both,
    }
}

/// Clear and shrink oversized UTF-8 repair scratch between files.
#[inline]
pub(in super::super) fn reset_storage(storage: &mut RaTreeStorage) {
    storage.repaired.0.clear();
    if storage.repaired.0.capacity() > REPAIRED_SOFT_CAP {
        storage.repaired.0.shrink_to(REPAIRED_SOFT_CAP);
    }
}

/// Detect malformed Rust frontmatter inputs whose `-` line triggers `ra_ap_parser`'s byte-2 slice bug.
pub(in super::super) fn has_malformed_frontmatter_boundary(
    input: LexemeText<'_>,
) -> FrontmatterBoundary {
    let mut text = input.0;
    if text.starts_with(SHEBANG_PREFIX) {
        let Some((_, rest)) = text.split_once('\n') else {
            return FrontmatterBoundary::Valid;
        };
        text = rest;
    }
    loop {
        let trimmed = text.trim_start_matches([' ', '\t', '\r']);
        if let Some(rest) = trimmed.strip_prefix('\n') {
            text = rest;
        } else {
            text = trimmed;
            break;
        }
    }
    if !text.starts_with(FRONTMATTER_FENCE) {
        return FrontmatterBoundary::Valid;
    }
    if text
        .lines()
        .skip(1)
        .any(|line| line.starts_with('-') && line.len() >= 2 && !line.is_char_boundary(2))
    {
        FrontmatterBoundary::Malformed
    } else {
        FrontmatterBoundary::Valid
    }
}

/// Outcome of assembling a Rowan `GreenNode` from `LexedStr` + `Output`.
pub(in super::super) enum GreenBuildOutcome {
    /// Parser failed to consume the token stream completely.
    Incomplete,
    /// Lexer or parser recorded at least one syntax diagnostic.
    Rejected,
    /// Complete syntax tree ready for zero-copy traversal.
    Ready {
        /// Completed Rowan parse tree.
        parsed: Parse<SyntaxNode>,
        /// Bitmask of lexical token kinds seen while interspersing trivia.
        token_kinds: KindMask,
    },
}

/// Byte end offset of `node` accounting for optional root BOM.
#[inline]
pub(in super::super) fn node_end(node: RaNode<'_>, bom: Offset) -> Offset {
    let len = u32::from(node.green.0.text_len());
    match node.position {
        NodePosition::Root => Offset::from(u32::from(bom).saturating_add(len)),
        NodePosition::Child => Offset::from(u32::from(node.start).saturating_add(len)),
    }
}

/// Exact `ByteSpan` of `node` accounting for optional root BOM.
#[inline]
pub(in super::super) fn node_span(node: RaNode<'_>, bom: Offset) -> ByteSpan {
    ByteSpan {
        start: node.start,
        end: node_end(node, bom),
    }
}

/// Whether `property` is answered by the lazy Rust `LexicalScopeServicePort`.
#[inline]
pub(in super::super) const fn is_binding_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::ScopeId
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve `SyntaxProperty::QualifiedName` lazily for path nodes.
pub(in super::super) fn lookup_qualified(
    root: GreenView<'_>,
    bom: Offset,
    cache: &OnceCell<FxHashMap<QualifiedSpanKey, QualifiedText>>,
    node: RaNode<'_>,
) -> SyntaxValue {
    if !matches!(
        schemas::raw_kind(node.green.0.kind().0),
        SyntaxKind::PATH_EXPR | SyntaxKind::PATH_TYPE | SyntaxKind::PATH
    ) {
        return SyntaxValue::Absent;
    }
    let map = cache.get_or_init(|| qualified::collect_qualified_names(root, bom));
    let span = QualifiedSpanKey {
        start: node.start,
        end: node_end(node, bom),
    };
    map.get(&span).map_or(SyntaxValue::Absent, |text| {
        SyntaxValue::Text(text.0.as_ref().into())
    })
}

/// Inspect `SyntaxProperty::QualifiedName` lazily as borrowed UTF-8 bytes without heap allocation.
pub(in super::super) fn with_qualified_bytes<R>(
    root: GreenView<'_>,
    bom: Offset,
    cache: &OnceCell<FxHashMap<QualifiedSpanKey, QualifiedText>>,
    node: RaNode<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    if !matches!(
        schemas::raw_kind(node.green.0.kind().0),
        SyntaxKind::PATH_EXPR | SyntaxKind::PATH_TYPE | SyntaxKind::PATH
    ) {
        return FactBytesMatch::Absent;
    }
    let map = cache.get_or_init(|| qualified::collect_qualified_names(root, bom));
    let span = QualifiedSpanKey {
        start: node.start,
        end: node_end(node, bom),
    };
    map.get(&span).map_or(FactBytesMatch::Absent, |text| {
        FactBytesMatch::Found(inspect(text.0.as_bytes()))
    })
}

/// Starting byte cursor for direct children of `parent`.
#[inline]
pub(in super::super) const fn child_cursor(parent: RaNode<'_>, bom: Offset) -> Offset {
    match parent.position {
        NodePosition::Root => bom,
        NodePosition::Child => parent.start,
    }
}

/// Outcome of UTF-8 repair and frontmatter boundary validation before lexing.
pub(in super::super) enum RepairedInput<'a> {
    /// Source rejected prior to parsing with a diagnostic span.
    RejectedAt(ByteSpan),
    /// Borrowed valid UTF-8 source slice paired with its BOM offset.
    Borrowed {
        /// Original UTF-8 source slice.
        full: LexemeText<'a>,
        /// Byte length of the leading UTF-8 BOM.
        bom: Offset,
    },
    /// Repaired UTF-8 text was written into `RaTreeStorage::repaired`.
    InStorage {
        /// Byte length of the leading UTF-8 BOM.
        bom: Offset,
    },
}

/// Validate BOM and frontmatter boundaries on UTF-8 text.
fn validate_utf8_boundaries(
    repaired_text: LexemeText<'_>,
) -> Result<Result<Offset, ByteSpan>, WalkError> {
    let text = repaired_text.0.strip_prefix(BOM).unwrap_or(repaired_text.0);
    let Ok(bom_len) = u32::try_from(repaired_text.0.len() - text.len()) else {
        return Err(WalkError::Library);
    };
    let bom = Offset::from(bom_len);
    if text.starts_with('#') && text.len() >= 2 && !text.is_char_boundary(2) {
        return Ok(Err(ByteSpan {
            start: bom,
            end: Offset::from(bom_len.saturating_add(1)),
        }));
    }
    if has_malformed_frontmatter_boundary(LexemeText(text)) == FrontmatterBoundary::Malformed {
        return Ok(Err(ByteSpan {
            start: bom,
            end: Offset::from(bom_len.saturating_add(3)),
        }));
    }
    Ok(Ok(bom))
}

/// Repair UTF-8 into `storage` when needed and validate frontmatter boundaries.
pub(in super::super) fn prepare_source<'a>(
    source: ByteSlice<'a>,
    storage: &mut RaTreeStorage,
) -> Result<RepairedInput<'a>, WalkError> {
    let bytes = <&[u8]>::from(source);
    let valid = ValidatedSource::from(source);
    match schemas::repaired(&valid, Count::from(bytes.len())).0 {
        Cow::Borrowed(text) => match validate_utf8_boundaries(LexemeText(text))? {
            Ok(bom) => Ok(RepairedInput::Borrowed {
                full: LexemeText(text),
                bom,
            }),
            Err(span) => Ok(RepairedInput::RejectedAt(span)),
        },
        Cow::Owned(owned) => {
            storage.repaired.0.clear();
            storage.repaired.0.push_str(&owned);
            match validate_utf8_boundaries(LexemeText(storage.repaired.0.as_str()))? {
                Ok(bom) => Ok(RepairedInput::InStorage { bom }),
                Err(span) => Ok(RepairedInput::RejectedAt(span)),
            }
        }
    }
}

/// Maximum weighted delimiter nesting cost safe for `ra_ap_parser` on a 2 MiB thread stack.
///
/// Unoptimized debug frames consume ~10x more stack per delimiter than optimized builds, and
/// block `{` frames consume ~1.8x more stack than `(`/`[` frames.
#[cfg(debug_assertions)]
const MAX_DELIMITER_NESTING_COST: usize = 192_usize;

/// Maximum weighted delimiter nesting cost safe for `ra_ap_parser` on a 2 MiB thread stack.
///
/// In optimized builds, `ra_ap_parser` handles >2,100 nested `(`/`[` and >1,050 nested `{`
/// (weighted cost 2 per `{`) within 2 MiB of stack space.
#[cfg(not(debug_assertions))]
const MAX_DELIMITER_NESTING_COST: usize = 2_100_usize;

/// Stack-cost weight of an opening brace `{` relative to `(`/`[`.
const BRACE_NESTING_WEIGHT: usize = 2_usize;

/// Outcome of checking lexed delimiter nesting depth before invoking recursive-descent `ra_ap_parser`.
pub(in super::super) enum NestingCheck {
    /// Nesting depth stays within safe stack bounds.
    Safe,
    /// Delimiter nesting exceeded safe stack depth at this source byte span.
    ExceededAt(ByteSpan),
}

/// Check weighted lexed delimiter nesting cost in `O(T)` before calling recursive-descent `ra_ap_parser`.
pub(in super::super) fn check_delimiter_nesting(
    source: LexemeText<'_>,
    lexed: &LexedStr<'_>,
    bom: Offset,
) -> NestingCheck {
    if lexed.len().saturating_mul(BRACE_NESTING_WEIGHT) <= MAX_DELIMITER_NESTING_COST {
        return NestingCheck::Safe;
    }
    let bytes = source.0.as_bytes();
    if bytes.len().saturating_mul(BRACE_NESTING_WEIGHT) <= MAX_DELIMITER_NESTING_COST {
        return NestingCheck::Safe;
    }
    let mut max_possible_cost = 0_usize;
    for &byte in bytes {
        max_possible_cost += if byte == b'{' {
            BRACE_NESTING_WEIGHT
        } else {
            usize::from(byte == b'(' || byte == b'[')
        };
    }
    if max_possible_cost <= MAX_DELIMITER_NESTING_COST {
        return NestingCheck::Safe;
    }
    let mut cost = 0_usize;
    let bom_bytes = u32::from(bom);
    for idx in 0_usize..lexed.len() {
        let kind = lexed.kind(idx);
        let delta = if kind == SyntaxKind::L_CURLY {
            BRACE_NESTING_WEIGHT
        } else {
            usize::from(matches!(kind, SyntaxKind::L_PAREN | SyntaxKind::L_BRACK))
        };
        if delta > 0_usize {
            cost = cost.saturating_add(delta);
            if cost > MAX_DELIMITER_NESTING_COST {
                let start = u32::try_from(lexed.text_start(idx))
                    .unwrap_or(u32::MAX)
                    .saturating_add(bom_bytes);
                let end = start.saturating_add(1_u32);
                return NestingCheck::ExceededAt(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                });
            }
        } else {
            let close_delta = if kind == SyntaxKind::R_CURLY {
                BRACE_NESTING_WEIGHT
            } else {
                usize::from(matches!(kind, SyntaxKind::R_PAREN | SyntaxKind::R_BRACK))
            };
            cost = cost.saturating_sub(close_delta);
        }
    }
    NestingCheck::Safe
}

/// Assemble a Rowan `GreenNode` and lexical `KindMask` from `lexed` and `output`.
pub(in super::super) fn build_green(lexed: &LexedStr<'_>, output: &Output) -> GreenBuildOutcome {
    let mut builder = SyntaxTreeBuilder::default();
    let mut has_error = lexed.errors().next().is_some();
    let mut kinds = KindMask::EMPTY;
    let complete = lexed.intersperse_trivia(output, &mut |step| match step {
        StrStep::Token { kind, text: lexeme } => {
            kinds.extend([syntax_types::kind_bits(schemas::kind_of(kind))]);
            builder.token(kind, lexeme);
        }
        StrStep::Enter { kind } => builder.start_node(kind),
        StrStep::Exit => builder.finish_node(),
        StrStep::Error { msg, pos } => {
            has_error = true;
            builder.error(
                msg.to_owned(),
                TextSize::new(u32::try_from(pos).unwrap_or(u32::MAX)),
            );
        }
    });
    let parsed = builder.finish();
    if !complete {
        GreenBuildOutcome::Incomplete
    } else if has_error {
        GreenBuildOutcome::Rejected
    } else {
        GreenBuildOutcome::Ready {
            parsed,
            token_kinds: kinds,
        }
    }
}
