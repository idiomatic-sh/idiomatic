//! Pure preorder-decision, anchor-target, and fast-path fact-byte helpers for `adapter.rs`.

use super::super::constants::WALK_STACK_INIT_CAP;
use super::super::schemas;
use super::super::types::{
    BorrowedLiteralFact, FrameLeave, GreenChild, GreenView, QualifiedLookup, QualifiedSpanKey,
    QualifiedText, RaFieldFilter, RaNode, StructuralDepth,
};
use super::traversal::{ChildVisitInput, WalkFrameMeta};
use super::{decorations, expressions, literals, traversal};
use crate::domain::fields::types::SiblingContext;
use crate::domain::labels::types::Precedence;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cell::OnceCell;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::schema::AnchorSpan;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SemanticEdge, SiblingEdges, SyntaxFactBytes, TokenSignificance, WalkDecision,
};
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty,
};

/// Optional ancestor trail accumulator for `locate_anchor_inner`.
pub(in super::super) enum AnchorTrail<'a, 'ast> {
    /// Discard ancestor nodes along the search path.
    Ignore,
    /// Append root-to-parent ancestors to this buffer.
    Collect(&'a mut Vec<RaNode<'ast>>),
}

/// Active stack frame pairing a Rowan child iterator with traversal metadata.
pub(in super::super) struct RaWalkFrame<'ast, I> {
    /// Exact-size forward iterator over direct Rowan green children.
    pub iter: I,
    /// Sibling and cursor metadata for this parent node.
    pub meta: WalkFrameMeta<'ast>,
}

/// Resolved `(target_span, target_kind)` pair for a semantic edge anchor lookup.
#[derive(Clone, Copy)]
pub(in super::super) enum AnchorTarget {
    /// No valid non-self declaration or shadowed anchor exists.
    Absent,
    /// Target anchor span and exact `SyntaxKind` to locate in the green tree.
    Found {
        /// Exact target anchor byte span.
        span: ByteSpan,
        /// Exact `SyntaxKind` of the target declaration node.
        kind: SyntaxKind,
    },
}

/// Validate a semantic anchor lookup against `anchor_kinds` and filter self-declaration edges.
#[inline]
pub(in super::super) fn resolve_anchor_target(
    node: RaNode<'_>,
    span: ByteSpan,
    edge: SemanticEdge,
    anchor: AnchorSpan,
    anchor_kinds: &FxHashMap<ByteSpan, SyntaxKind>,
) -> AnchorTarget {
    let AnchorSpan::Found(target_span) = anchor else {
        return AnchorTarget::Absent;
    };
    let Some(&target_kind) = anchor_kinds.get(&target_span) else {
        return AnchorTarget::Absent;
    };
    if edge == SemanticEdge::Declaration
        && target_span == span
        && schemas::raw_kind(node.green.0.kind().0) == target_kind
    {
        return AnchorTarget::Absent;
    }
    AnchorTarget::Found {
        span: target_span,
        kind: target_kind,
    }
}

/// Whether `wanted` accepts a child with incoming `field`.
#[inline]
pub(in super::super) fn field_filter_accepts(wanted: RaFieldFilter, field: FieldCode) -> Flag {
    match wanted {
        RaFieldFilter::All => Flag::Raised,
        RaFieldFilter::Only(target) if field == target => Flag::Raised,
        RaFieldFilter::Only(_) => Flag::Lowered,
    }
}

/// Closed transition result for applying one [`WalkDecision`] during preorder traversal.
pub(in super::super) enum WalkStep<'ast> {
    /// Descend into the node's children with exit leave action and updated structural depth.
    Descend {
        /// Exit action to execute when leaving this node's children.
        leave: FrameLeave<'ast>,
        /// Updated active `DescendStructuralOnly` depth.
        depth: StructuralDepth,
    },
    /// Skip all descendants of this node.
    Skip,
}

/// Map a visitor [`WalkDecision`] to its next [`WalkStep`] without mutable out-parameters.
#[inline]
pub(in super::super) const fn apply_walk_decision<'ast>(
    decision: WalkDecision,
    node: RaNode<'ast>,
    depth: StructuralDepth,
) -> WalkStep<'ast> {
    match decision {
        WalkDecision::Descend => WalkStep::Descend {
            leave: FrameLeave::Leave(node),
            depth,
        },
        WalkDecision::DescendStructuralOnly => WalkStep::Descend {
            leave: FrameLeave::LeaveStructural(node),
            depth: StructuralDepth(depth.0.saturating_add(1_usize)),
        },
        WalkDecision::SkipSubtree => WalkStep::Skip,
    }
}

/// Project a `SyntaxProperty::BindingKind` lexical-scope value into `SyntaxFactBytes`.
#[inline]
pub(in super::super) fn binding_kind_fact_bytes(val: SyntaxValue) -> SyntaxFactBytes<'static> {
    match val {
        SyntaxValue::Text(text) => SyntaxFactBytes::Text(text),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => SyntaxFactBytes::Absent,
    }
}

/// Resolve all non-`BindingKind` `SyntaxProperty` queries directly into `SyntaxFactBytes`.
#[inline]
pub(in super::super) fn resolve_fact_bytes<'a>(
    root: GreenView<'_>,
    bom: Offset,
    qualified: &'a OnceCell<FxHashMap<QualifiedSpanKey, QualifiedText>>,
    node: RaNode<'a>,
    property: SyntaxProperty,
) -> Result<SyntaxFactBytes<'a>, WalkError> {
    match property {
        SyntaxProperty::QualifiedName => Ok(
            match traversal::lookup_qualified_str(root, bom, qualified, node) {
                QualifiedLookup::Found(text) => SyntaxFactBytes::Borrowed(text.0.as_bytes().into()),
                QualifiedLookup::Absent => SyntaxFactBytes::Absent,
            },
        ),
        SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::StringDecoded => Ok(
            match literals::borrowed_literal_fact(node.green, property) {
                BorrowedLiteralFact::Borrowed(text) => {
                    SyntaxFactBytes::Borrowed(text.0.as_bytes().into())
                }
                BorrowedLiteralFact::Owned(text) => SyntaxFactBytes::from(text.0.as_ref()),
                BorrowedLiteralFact::Absent => SyntaxFactBytes::Absent,
            },
        ),
        SyntaxProperty::ExpressionKey => Ok(match expressions::expression_key_shape(node.green) {
            Ok(shape) => SyntaxFactBytes::from(shape.0),
            Err(_) => SyntaxFactBytes::Absent,
        }),
        SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments => {
            Ok(decorations::decoration_fact_bytes(node.green, property))
        }
        SyntaxProperty::NumericOrder => Ok(literals::numeric_order_bytes(node.green)),
        SyntaxProperty::ExpressionPure
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::NumericValue
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::ScopeId
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingDeclaration => Ok(SyntaxFactBytes::Absent),
        SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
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

/// Direct Rowan token descriptor produced while scanning one green node's children.
pub(in super::super) struct DirectTokenInfo {
    /// Raw rust-analyzer token kind.
    pub raw: SyntaxKind,
    /// Provider vocabulary kind.
    pub kind: Kind,
    /// Vocabulary kind bits.
    pub bits: KindBits,
    /// Significant vs trivia classification.
    pub significance: TokenSignificance,
    /// Exact file byte span.
    pub span: ByteSpan,
}

/// Iterate direct token children of `green` with exact file byte spans starting at `start`.
pub(in super::super) fn direct_tokens(
    green: GreenView<'_>,
    start: Offset,
) -> impl Iterator<Item = DirectTokenInfo> + '_ {
    let mut cursor = u32::from(start);
    green.0.children().filter_map(move |child| {
        let len = u32::from(child.text_len());
        let tok_start = cursor;
        cursor = cursor.saturating_add(len);
        let NodeOrToken::Token(tok) = child else {
            return None;
        };
        let raw = schemas::raw_kind(tok.kind().0);
        let kind = schemas::kind_of(raw);
        let significance = if raw.is_trivia() {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        Some(DirectTokenInfo {
            raw,
            kind,
            bits: syntax_types::kind_bits(kind),
            significance,
            span: ByteSpan {
                start: Offset::from(tok_start),
                end: Offset::from(tok_start.saturating_add(len)),
            },
        })
    })
}

/// Direct Rowan child-node descriptor with precomputed sibling context for field-role assignment.
pub(in super::super) struct DirectChildInfo<'ast> {
    /// Borrowed child green node.
    pub green: GreenView<'ast>,
    /// Start byte offset in file coordinates.
    pub start: Offset,
    /// Provider vocabulary kind of this child node.
    pub child_kind: Kind,
    /// Dense child node ordinal among node children.
    pub ordinal: ChildOrdinal,
    /// Sibling adjacency flags among all green children.
    pub sib_edges: SiblingEdges,
    /// Precomputed sibling context for `FieldsServicePort::role`.
    pub sibling_ctx: SiblingContext,
}

/// Iterate direct child production nodes of `parent` with exact offsets and sibling context.
pub(in super::super) fn direct_child_nodes<'ast>(
    parent: RaNode<'ast>,
    bom: Offset,
) -> impl Iterator<Item = DirectChildInfo<'ast>> + 'ast {
    let raw_parent = schemas::raw_kind(parent.green.0.kind().0);
    let shape = traversal::parent_shape(parent.green, raw_parent);
    let mut cursor = u32::from(traversal::child_cursor(parent, bom));
    let mut node_index = 0_u32;
    let mut prior = Precedence::Alone;
    let mut trees = Precedence::Alone;
    let total_green = Count::from(parent.green.0.children().len());

    parent
        .green
        .0
        .children()
        .enumerate()
        .filter_map(move |(green_idx, child)| {
            let child_len = u32::from(child.text_len());
            let start = Offset::from(cursor);
            cursor = cursor.saturating_add(child_len);
            let NodeOrToken::Node(green) = child else {
                return None;
            };
            let child_kind = schemas::kind_of(schemas::raw_kind(green.kind().0));
            let ordinal = ChildOrdinal::from(node_index);
            let sibling_ctx = traversal::sibling_context(shape, ordinal, prior, trees);
            let sib_edges = traversal::sibling_edges_for(Count::from(green_idx), total_green);
            node_index += 1;
            if child_kind != Kind::Node(Node::Attr) {
                prior = Precedence::Preceded;
            }
            if child_kind == Kind::Node(Node::TokenTree) {
                trees = Precedence::Preceded;
            }
            Some(DirectChildInfo {
                green: GreenView(green),
                start,
                child_kind,
                ordinal,
                sib_edges,
                sibling_ctx,
            })
        })
}

/// Single step outcome during O(depth) declaration-anchor descent.
pub(in super::super) enum LocateStep<'ast> {
    /// Continue descending into this child node.
    Descend(RaNode<'ast>),
    /// No child spans `target_span`; search failed (trail already restored).
    Missing,
}

/// Saved ancestor-trail length restored if an anchor search fails.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(in super::super) struct TrailBase(pub(in super::super) usize);

/// Closed outcome of applying one visitor `WalkDecision` onto `RaWalkStack`.
pub(in super::super) enum DecisionOutcome<'ast> {
    /// Descend into the node's children with this exit leave action.
    Descend(FrameLeave<'ast>),
    /// Skip all descendants of this node.
    Skip,
}

/// Precomputed root kind metadata for initializing [`RaWalkStack`].
pub(in super::super) struct RootWalkMeta {
    /// Raw rust-analyzer syntax kind of root.
    pub raw: SyntaxKind,
    /// Provider vocabulary kind of root.
    pub kind: Kind,
    /// Vocabulary kind bits of root.
    pub bits: KindBits,
    /// Child start cursor for root.
    pub cursor: Offset,
}

/// Compute root kind metadata and child cursor for preorder traversal startup.
#[inline]
pub(in super::super) fn root_walk_meta(root: RaNode<'_>, bom: Offset) -> RootWalkMeta {
    let raw = schemas::raw_kind(root.green.0.kind().0);
    let kind = schemas::kind_of(raw);
    RootWalkMeta {
        raw,
        kind,
        bits: syntax_types::kind_bits(kind),
        cursor: traversal::child_cursor(root, bom),
    }
}

/// Pick the unique child containing `target_span` and update `trail` in place.
pub(in super::super) fn locate_anchor_step<'ast>(
    cur: RaNode<'ast>,
    kids: &[RaNode<'ast>],
    bom: Offset,
    target_span: ByteSpan,
    base: TrailBase,
    trail: &mut AnchorTrail<'_, 'ast>,
) -> LocateStep<'ast> {
    let idx = kids.partition_point(|cand| traversal::node_end(*cand, bom) < target_span.end);
    let Some(&child) = kids.get(idx) else {
        if let AnchorTrail::Collect(buf) = trail {
            buf.truncate(base.0);
        }
        return LocateStep::Missing;
    };
    let span = traversal::node_span(child, bom);
    if span.start <= target_span.start && target_span.end <= span.end {
        if let AnchorTrail::Collect(buf) = trail {
            buf.push(cur);
        }
        LocateStep::Descend(child)
    } else {
        if let AnchorTrail::Collect(buf) = trail {
            buf.truncate(base.0);
        }
        LocateStep::Missing
    }
}

/// Next traversal event produced by [`RaWalkStack::next_event`].
pub(in super::super) enum RaWalkEvent<'ast> {
    /// Traversal stack is empty.
    Done,
    /// Post-order exit notification for a finished branch frame.
    Leave(RaNode<'ast>),
    /// Next direct child production ready for interest filtering and visit.
    Child {
        /// Child metadata and span.
        input: ChildVisitInput<'ast>,
        /// Start cursor for descending into this child's children.
        cursor: Offset,
    },
}

/// Explicit iterative preorder stack managing Rowan green child iterators and structural depth.
pub(in super::super) struct RaWalkStack<'ast, I> {
    /// Active frame stack.
    frames: Vec<RaWalkFrame<'ast, I>>,
    /// Nesting count of open `DescendStructuralOnly` frames.
    depth: StructuralDepth,
}

impl<'ast, I> RaWalkStack<'ast, I>
where
    I: ExactSizeIterator<Item = GreenChild<'ast>>,
{
    /// Initialize an empty traversal stack at `depth`.
    #[inline]
    pub(in super::super) fn new(depth: StructuralDepth) -> Self {
        Self {
            frames: Vec::with_capacity(WALK_STACK_INIT_CAP),
            depth,
        }
    }

    /// Whether traversal is currently inside a `DescendStructuralOnly` subtree.
    #[inline]
    pub(in super::super) const fn in_structural_only(&self) -> Flag {
        if self.depth.0 > 0_usize {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Record a visitor [`WalkDecision`] and return the frame leave action when descending.
    #[inline]
    pub(in super::super) fn apply_decision(
        &mut self,
        decision: WalkDecision,
        node: RaNode<'ast>,
    ) -> DecisionOutcome<'ast> {
        match apply_walk_decision(decision, node, self.depth) {
            WalkStep::Descend { leave, depth } => {
                self.depth = depth;
                DecisionOutcome::Descend(leave)
            }
            WalkStep::Skip => DecisionOutcome::Skip,
        }
    }

    /// Push a child-iterator frame onto the stack.
    #[inline]
    pub(in super::super) fn push_frame(
        &mut self,
        green: GreenView<'ast>,
        raw: SyntaxKind,
        kind: Kind,
        cursor: Offset,
        iter: I,
        leave: FrameLeave<'ast>,
    ) {
        let meta = WalkFrameMeta::enter(green, raw, kind, cursor, Count::from(iter.len()), leave);
        self.frames.push(RaWalkFrame { iter, meta });
    }

    /// Push a child-iterator frame from `input` and `cursor` onto the stack.
    #[inline]
    pub(in super::super) fn push_child_frame(
        &mut self,
        input: &ChildVisitInput<'ast>,
        cursor: Offset,
        iter: I,
        leave: FrameLeave<'ast>,
    ) {
        self.push_frame(
            input.green,
            input.raw_child,
            input.child_kind,
            cursor,
            iter,
            leave,
        );
    }

    /// Push the root frame onto the stack from precomputed `meta`.
    #[inline]
    pub(in super::super) fn push_root_frame(
        &mut self,
        root: GreenView<'ast>,
        meta: &RootWalkMeta,
        iter: I,
        leave: FrameLeave<'ast>,
    ) {
        self.push_frame(root, meta.raw, meta.kind, meta.cursor, iter, leave);
    }

    /// Advance the stack until the next child node, branch leave, or completion.
    #[inline]
    pub(in super::super) fn next_event(&mut self) -> RaWalkEvent<'ast> {
        while let Some(frame) = self.frames.last_mut() {
            let Some(child) = frame.iter.next() else {
                if let Some(popped) = self.frames.pop() {
                    match popped.meta.into_leave() {
                        FrameLeave::None => {}
                        FrameLeave::Leave(node) => return RaWalkEvent::Leave(node),
                        FrameLeave::LeaveStructural(node) => {
                            self.depth = StructuralDepth(self.depth.0.saturating_sub(1_usize));
                            return RaWalkEvent::Leave(node);
                        }
                    }
                }
                continue;
            };
            let child_len = schemas::green_child_len(child);
            let position = frame.meta.advance_child(child_len);
            let GreenChild::Node { green, .. } = child else {
                continue;
            };
            let input = frame.meta.next_child_input(green, position, child_len);
            return RaWalkEvent::Child {
                input,
                cursor: position.cursor(),
            };
        }
        RaWalkEvent::Done
    }
}
