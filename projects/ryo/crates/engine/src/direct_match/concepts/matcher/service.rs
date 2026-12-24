//! Stateless direct-pull evaluation of `CompiledShape` over `SyntaxTreeServicePort`.

use super::interface::{MatcherServicePort, NodeContext};
use crate::direct_match::schema::{
    BoundNode, BoundSlot, CapturePattern, CompiledEdge, CompiledShape, LineExact, NodeIdentity,
    RequiredNeedle, SourceExact,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgePath, MatchElement, Navigation, Seal};
use std::ops::Range;

/// Stateless direct-pull matcher service.
pub(super) struct MatcherService;

/// Canonical structural identity independent of how a node or token was reached.
const fn canonical_id(span: ByteSpan, kind: KindBits) -> NodeIdentity {
    NodeIdentity {
        start: span.start.0,
        end: span.end.0,
        kind: kind.0,
    }
}

/// Either a live AST production or a pulled direct lexical token candidate.
#[derive(Clone, Copy)]
enum Candidate<Node> {
    /// Live AST production with its cached structural facts.
    Node {
        /// Zero-copy native handle.
        node: Node,
        /// Cached structural facts.
        facts: NodeFacts,
        /// Canonical identity.
        id: NodeIdentity,
        /// Zero-based position inside the matched field list.
        field_index: Count,
    },
    /// Direct lexical leaf token inside an enclosing production.
    Token {
        /// Enclosing native AST production that directly owns this token.
        owner: Node,
        /// Token vocabulary kind, incoming field, and byte span.
        token: SyntaxToken,
        /// Canonical identity.
        id: NodeIdentity,
        /// Zero-based position inside the matched field list.
        field_index: Count,
    },
}

impl<Node: Copy> Candidate<Node> {
    /// Vocabulary kind of this candidate.
    const fn kind(self) -> KindBits {
        match self {
            Self::Node { facts, .. } => facts.kind,
            Self::Token { token, .. } => token.kind,
        }
    }

    /// Operator tag of this candidate (always `Absent` for lexical leaves).
    const fn tag(self) -> OperatorTag {
        match self {
            Self::Node { facts, .. } => facts.tag,
            Self::Token { .. } => OperatorTag::Absent,
        }
    }

    /// Source byte span of this candidate.
    const fn span(self) -> ByteSpan {
        match self {
            Self::Node { facts, .. } => facts.span,
            Self::Token { token, .. } => token.span,
        }
    }

    /// Canonical structural identity of this candidate.
    const fn id(self) -> NodeIdentity {
        match self {
            Self::Node { id, .. } | Self::Token { id, .. } => id,
        }
    }

    /// Zero-based field position of this candidate.
    const fn field_index(self) -> Count {
        match self {
            Self::Node { field_index, .. } | Self::Token { field_index, .. } => field_index,
        }
    }

    /// Underlying `BoundNode` handle (`Node` for productions, `Token` for direct lexical tokens).
    const fn bound_node(self) -> BoundNode<Node> {
        match self {
            Self::Node { node, .. } => BoundNode::Node(node),
            Self::Token { owner, token, .. } => BoundNode::Token { owner, token },
        }
    }
}

/// Optional incoming grammar field filter for child/field axes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldFilter {
    /// Accept any child or token regardless of incoming field.
    Any,
    /// Accept only direct children or tokens with this exact field code.
    Exact(FieldCode),
}

impl FieldFilter {
    /// Whether `field` matches this filter.
    const fn accepts(self, field: FieldCode) -> Flag {
        match self {
            Self::Any => Flag::Raised,
            Self::Exact(wanted) => {
                if field.0 == wanted.0 {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        }
    }
}

/// Whether `owner_span`'s source bytes satisfy `required_needle` (short-circuits token queries).
fn span_has_required_needle(
    source: &[u8],
    span: ByteSpan,
    needle: &RequiredNeedle,
) -> Result<Flag, WalkError> {
    if matches!(needle, RequiredNeedle::None) {
        return Ok(Flag::Raised);
    }
    let start = usize::try_from(u32::from(span.start)).map_err(|_error| WalkError::Library)?;
    let end = usize::try_from(u32::from(span.end)).map_err(|_error| WalkError::Library)?;
    let slice = source.get(start..end).ok_or(WalkError::Library)?;
    Ok(needle.matches(slice))
}

/// Borrowed navigation environment mutated in place during nested shape evaluation.
struct EvalEnv<'a, T: SyntaxTreeServicePort> {
    /// Read-only native syntax tree.
    tree: &'a T,
    /// Original file bytes.
    source: &'a [u8],
    /// Lazily populated byte offsets of line starts.
    line_starts: &'a mut Vec<usize>,
    /// Read-only ancestor slice borrowed directly from `direct_walk` (zero per-node copy).
    base_ancestors: &'a [AncestorFrame<T::Node>],
    /// Extra ancestor frames pushed only when descending into child/descendant edges.
    extra_ancestors: &'a mut Vec<AncestorFrame<T::Node>>,
    /// Currently visited root node whose direct children are immutably cached across clauses.
    root_node: T::Node,
    /// Immutable cached direct children of `root_node`.
    root_children: &'a [T::Node],
    /// Immutable cached `NodeFacts` parallel to `root_children`.
    root_child_facts: &'a [NodeFacts],
    /// Whether `root_children` and `root_child_facts` are populated for `root_node`.
    root_children_valid: Flag,
    /// Direct siblings of the current candidate's parent.
    siblings: &'a [T::Node],
    /// Index of the current candidate inside `siblings`.
    sibling_index: usize,
}

impl<T: SyntaxTreeServicePort> EvalEnv<'_, T> {
    /// Borrow the immediate parent frame across `extra_ancestors` then `base_ancestors`.
    fn last_ancestor(&self) -> Option<AncestorFrame<T::Node>> {
        self.extra_ancestors
            .last()
            .or_else(|| self.base_ancestors.last())
            .copied()
    }
}

/// Per-edge witness accumulator preserving grouped row ranges or count-only verdicts (zero alloc).
struct WitnessAcc<Node> {
    /// Flattened binding rows across all matched elements (empty in count-only mode).
    rows: Vec<Vec<BoundSlot<Node>>>,
    /// Contiguous slice range inside `rows` belonging to each matched element.
    ranges: Vec<Range<usize>>,
    /// Distinct matched witness elements (always maintained even in count-only mode).
    elements: usize,
    /// Raised when witness rows must be collected; Lowered for zero-alloc existence/count checks.
    collect_rows: Flag,
}

impl<Node> WitnessAcc<Node> {
    /// Create an empty witness accumulator with explicit row-collection mode.
    const fn with_mode(collect_rows: Flag) -> Self {
        Self {
            rows: Vec::new(),
            ranges: Vec::new(),
            elements: 0,
            collect_rows,
        }
    }

    /// Create a zero-allocation count-only accumulator.
    const fn count_only() -> Self {
        Self::with_mode(Flag::Lowered)
    }

    /// Number of distinct matched witness elements.
    const fn count(&self) -> usize {
        self.elements
    }

    /// Record one matched witness in count-only mode without allocating any rows.
    fn record_count_only(&mut self) {
        self.elements += 1;
    }

    /// Record a matched witness element spanning `start..self.rows.len()` if non-empty.
    fn finish_element(&mut self, start: usize) {
        if self.rows.len() > start {
            self.ranges.push(start..self.rows.len());
            self.elements += 1;
        }
    }
}

impl MatcherServicePort for MatcherService {
    fn match_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        node: T::Node,
        facts: NodeFacts,
        shape: &CompiledShape,
        out: &mut Vec<Vec<BoundSlot<T::Node>>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        let candidate = Candidate::Node {
            node,
            facts,
            id: canonical_id(facts.span, facts.kind),
            field_index: Count(0),
        };
        if !matches_local(ctx.source, ctx.line_starts, candidate, shape)? {
            return Ok(());
        }
        let mut env = EvalEnv {
            tree: ctx.tree,
            source: ctx.source,
            line_starts: ctx.line_starts,
            base_ancestors: ctx.base_ancestors,
            extra_ancestors: ctx.extra_ancestors,
            root_node: node,
            root_children: ctx.root_children,
            root_child_facts: ctx.root_child_facts,
            root_children_valid: ctx.root_children_valid,
            siblings: ctx.siblings,
            sibling_index: ctx.sibling_index.0,
        };
        eval_shape(&mut env, candidate, shape, out)
    }

    fn match_token_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        owner: AncestorFrame<T::Node>,
        token: SyntaxToken,
        shape: &CompiledShape,
        out: &mut Vec<Vec<BoundSlot<T::Node>>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        let candidate = Candidate::Token {
            owner: owner.node,
            token,
            id: canonical_id(token.span, token.kind),
            field_index: Count(0),
        };
        if !matches_local(ctx.source, ctx.line_starts, candidate, shape)? {
            return Ok(());
        }
        ctx.extra_ancestors.push(owner);
        let mut env = EvalEnv {
            tree: ctx.tree,
            source: ctx.source,
            line_starts: ctx.line_starts,
            base_ancestors: ctx.base_ancestors,
            extra_ancestors: ctx.extra_ancestors,
            root_node: owner.node,
            root_children: ctx.root_children,
            root_child_facts: ctx.root_child_facts,
            root_children_valid: ctx.root_children_valid,
            siblings: &[],
            sibling_index: 0,
        };
        let status = eval_shape(&mut env, candidate, shape, out);
        let _popped = env.extra_ancestors.pop();
        status
    }
}

/// Check O(1) kind, element category, operator tag, source bytes, line, line-head, and regexes.
fn matches_local<Node>(
    source: &[u8],
    line_starts: &mut Vec<usize>,
    candidate: Candidate<Node>,
    shape: &CompiledShape,
) -> Result<bool, WalkError>
where
    Node: Copy,
{
    let element_ok = match (shape.element, candidate) {
        (MatchElement::Node, Candidate::Node { .. })
        | (MatchElement::Token, Candidate::Token { .. })
        | (MatchElement::Element, _) => true,
        (MatchElement::Node, Candidate::Token { .. })
        | (MatchElement::Token, Candidate::Node { .. }) => false,
    };
    if !element_ok {
        return Ok(false);
    }
    if let TokenSelection::Only(mask) = shape.kind_mask
        && mask.contains(candidate.kind()) == Flag::Lowered
    {
        return Ok(false);
    }
    if !shape.tags.is_empty() {
        let OperatorTag::Kind(tag) = candidate.tag() else {
            return Ok(false);
        };
        if !shape.tags.contains(&tag) {
            return Ok(false);
        }
    }
    let span = candidate.span();
    let start = usize::try_from(u32::from(span.start)).map_err(|_error| WalkError::Library)?;
    let end = usize::try_from(u32::from(span.end)).map_err(|_error| WalkError::Library)?;
    let bytes = source.get(start..end).ok_or(WalkError::Library)?;

    if let SourceExact::Exact(expected) = &shape.source_exact
        && bytes != expected.as_ref()
    {
        return Ok(false);
    }
    if shape.required_needle.matches(bytes) == Flag::Lowered {
        return Ok(false);
    }
    if let LineExact::Exact(wanted) = shape.line_exact {
        let line = start_line(source, line_starts, start);
        if line != wanted.0 {
            return Ok(false);
        }
    }
    if shape.line_head == Flag::Raised {
        let prefix = source.get(..start).ok_or(WalkError::Library)?;
        if !prefix
            .iter()
            .rev()
            .take_while(|&&byte| byte != b'\n')
            .all(u8::is_ascii_whitespace)
        {
            return Ok(false);
        }
    }
    for pattern in &shape.matches {
        if !pattern.is_match(bytes) {
            return Ok(false);
        }
    }
    for pattern in &shape.excludes {
        if pattern.is_match(bytes) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Zero-allocation existence check for a candidate after `matches_local` passed.
fn eval_shape_exists<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if shape.capture != CaptureMode::Local
        && let CapturePattern::Group(regex) = &shape.capture_pattern
    {
        let span = candidate.span();
        let lo = usize::try_from(u32::from(span.start)).map_err(|_error| WalkError::Library)?;
        let hi = usize::try_from(u32::from(span.end)).map_err(|_error| WalkError::Library)?;
        let bytes = env.source.get(lo..hi).ok_or(WalkError::Library)?;
        if !regex.is_match(bytes) {
            return Ok(Flag::Lowered);
        }
    }
    for edge in &shape.edges {
        let mut acc = WitnessAcc::count_only();
        eval_edge(env, candidate, edge, &mut acc)?;
        if !seal_accepts(edge.seal, acc.count()) {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Evaluate one locally matched candidate into `acc` (zero-alloc when `acc.collect_rows == Lowered`).
fn eval_candidate_into_acc<T>(
    env: &mut EvalEnv<'_, T>,
    cand: Candidate<T::Node>,
    target: &CompiledShape,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if acc.collect_rows == Flag::Lowered {
        if eval_shape_exists(env, cand, target)? == Flag::Raised {
            acc.record_count_only();
        }
        return Ok(());
    }
    let before = acc.rows.len();
    eval_shape(env, cand, target, &mut acc.rows)?;
    acc.finish_element(before);
    Ok(())
}

/// Evaluate `shape` (after `matches_local` already passed) and emit all surviving binding rows.
///
/// Defers `initial_bindings` heap allocation until all edges pass (or a capturing edge succeeds).
fn eval_shape<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
    out: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if shape.edges.is_empty() {
        let init = initial_bindings(env.source, candidate, shape)?;
        out.extend(init);
        return Ok(());
    }

    let mut rows: Vec<Vec<BoundSlot<T::Node>>> = Vec::new();
    let mut rows_ready = Flag::Lowered;

    for edge in &shape.edges {
        let collect = if edge.seal == Seal::Absent || edge.target.has_captures == Flag::Lowered {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let mut acc = WitnessAcc::with_mode(collect);
        eval_edge(env, candidate, edge, &mut acc)?;
        if !seal_accepts(edge.seal, acc.count()) {
            return Ok(());
        }
        if collect == Flag::Lowered {
            continue;
        }
        let selected: &[Vec<BoundSlot<T::Node>>] = match edge.seal {
            Seal::First => match acc.ranges.first() {
                Some(range) => acc.rows.get(range.clone()).unwrap_or_default(),
                None => &[],
            },
            Seal::Last => match acc.ranges.last() {
                Some(range) => acc.rows.get(range.clone()).unwrap_or_default(),
                None => &[],
            },
            Seal::Absent => &[],
            Seal::Exists | Seal::Count(_) | Seal::MoreThan(_) => &acc.rows,
        };
        if !selected.is_empty() && selected.iter().any(|row| !row.is_empty()) {
            if rows_ready == Flag::Lowered {
                rows = initial_bindings(env.source, candidate, shape)?;
                if rows.is_empty() {
                    return Ok(());
                }
                rows_ready = Flag::Raised;
            }
            let mut combined = Vec::with_capacity(rows.len() * selected.len());
            for prefix in &rows {
                for suffix in selected {
                    let mut merged = Vec::with_capacity(prefix.len() + suffix.len());
                    merged.extend_from_slice(prefix);
                    merged.extend_from_slice(suffix);
                    combined.push(merged);
                }
            }
            rows = combined;
        }
    }

    if rows_ready == Flag::Lowered {
        let init = initial_bindings(env.source, candidate, shape)?;
        out.extend(init);
    } else {
        out.extend(rows);
    }
    Ok(())
}

/// Produce initial binding rows from `shape.capture` and `shape.capture_pattern`.
fn initial_bindings<Node>(
    source: &[u8],
    candidate: Candidate<Node>,
    shape: &CompiledShape,
) -> Result<Vec<Vec<BoundSlot<Node>>>, WalkError>
where
    Node: Copy,
{
    let slot = match shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) => index,
        CaptureMode::Local => return Ok(vec![Vec::new()]),
    };
    let span = candidate.span();
    let start_u32 = u32::from(span.start);
    let end_u32 = u32::from(span.end);
    match &shape.capture_pattern {
        CapturePattern::Whole => Ok(vec![vec![BoundSlot {
            slot,
            id: candidate.id(),
            start: start_u32,
            end: end_u32,
            field_index: candidate.field_index(),
            node: candidate.bound_node(),
        }]]),
        CapturePattern::Group(regex) => {
            let lo = usize::try_from(start_u32).map_err(|_error| WalkError::Library)?;
            let hi = usize::try_from(end_u32).map_err(|_error| WalkError::Library)?;
            let bytes = source.get(lo..hi).ok_or(WalkError::Library)?;
            let mut rows = Vec::new();
            for cap in regex.captures_iter(bytes) {
                let group = cap.get(1).ok_or(WalkError::Library)?;
                let cap_start = start_u32
                    + u32::try_from(group.start()).map_err(|_error| WalkError::Library)?;
                let cap_end =
                    start_u32 + u32::try_from(group.end()).map_err(|_error| WalkError::Library)?;
                rows.push(vec![BoundSlot {
                    slot,
                    id: candidate.id(),
                    start: cap_start,
                    end: cap_end,
                    field_index: candidate.field_index(),
                    node: BoundNode::Leaf,
                }]);
            }
            Ok(rows)
        }
    }
}

/// Check whether `count` matched witnesses satisfy `seal`.
const fn seal_accepts(seal: Seal, count: usize) -> bool {
    match seal {
        Seal::Exists | Seal::First | Seal::Last => count != 0,
        Seal::Absent => count == 0,
        Seal::Count(expected) => count == expected.0,
        Seal::MoreThan(bound) => count > bound.0,
    }
}

/// Dispatch one `CompiledEdge` across all 12 `Navigation` axes directly over `SyntaxTreeServicePort`.
fn eval_edge<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    match edge.navigation {
        Navigation::Field(field) => {
            eval_child_axis(env, owner, FieldFilter::Exact(field), edge, acc)
        }
        Navigation::Child => eval_child_axis(env, owner, FieldFilter::Any, edge, acc),
        Navigation::Descendant => eval_descendant_axis(env, owner, edge, acc),
        Navigation::Parent => eval_parent_axis(env, edge, acc),
        Navigation::Ancestor => eval_ancestor_axis(env, edge, Flag::Lowered, acc),
        Navigation::Nearest => eval_ancestor_axis(env, edge, Flag::Raised, acc),
        Navigation::Prev
        | Navigation::Prior
        | Navigation::Next
        | Navigation::After
        | Navigation::Before
        | Navigation::Leading => eval_sibling_axis(env, owner, edge, acc),
    }
}

/// Direct child item ordered by source byte start when `MatchElement::Element` merges nodes & tokens.
enum DirectItem<Node> {
    /// Direct child AST production with its index inside `children`.
    Node {
        /// Child node handle.
        node: Node,
        /// Cached structural facts of `node`.
        facts: NodeFacts,
        /// Index of `node` inside its parent's child slice.
        child_idx: usize,
    },
    /// Direct child lexical token owned by the parent.
    Token(SyntaxToken),
}

impl<Node> DirectItem<Node> {
    /// Inclusive byte start for source-order merging.
    fn start(&self) -> u32 {
        match self {
            Self::Node { facts, .. } => u32::from(facts.span.start),
            Self::Token(tok) => u32::from(tok.span.start),
        }
    }
}

/// Collect matching direct children and/or tokens of `owner_node` in source order.
fn collect_direct_items<T>(
    tree: &T,
    owner_node: T::Node,
    children: &[T::Node],
    required_field: FieldFilter,
    element: MatchElement,
    token_selection: TokenSelection,
) -> Vec<DirectItem<T::Node>>
where
    T: SyntaxTreeServicePort,
{
    let want_nodes = element != MatchElement::Token;
    let want_tokens = element != MatchElement::Node;
    let mut items = Vec::new();
    if want_nodes {
        for (child_idx, &child_node) in children.iter().enumerate() {
            let child_facts = tree.node(child_node);
            if required_field.accepts(child_facts.field) == Flag::Lowered {
                continue;
            }
            items.push(DirectItem::Node {
                node: child_node,
                facts: child_facts,
                child_idx,
            });
        }
    }
    if want_tokens {
        let mut tokens = Vec::new();
        tree.tokens(owner_node, token_selection, &mut tokens);
        for tok in tokens {
            if required_field.accepts(tok.field) == Flag::Lowered {
                continue;
            }
            items.push(DirectItem::Token(tok));
        }
    }
    if want_nodes && want_tokens {
        items.sort_by_key(DirectItem::start);
    }
    items
}

/// Pull direct children (`Field(f)` or `Child`) in source order, unwrapping `Through(Wrapper)`.
fn eval_child_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    required_field: FieldFilter,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Candidate::Node {
        node: owner_node,
        facts: owner_facts,
        ..
    } = owner
    else {
        return Ok(());
    };

    let want_nodes = edge.target.element != MatchElement::Token;
    let want_tokens = edge.target.element != MatchElement::Node;

    // Short-circuit token-only edges before querying `tree.tokens` if required bytes are absent.
    if !want_nodes
        && want_tokens
        && span_has_required_needle(env.source, owner_facts.span, &edge.target.required_needle)?
            == Flag::Lowered
    {
        return Ok(());
    }

    let use_root_cache =
        want_nodes && owner_node == env.root_node && env.root_children_valid == Flag::Raised;
    let mut owned_children = Vec::new();
    let (children, cached_facts): (&[T::Node], &[NodeFacts]) = if use_root_cache {
        (env.root_children, env.root_child_facts)
    } else {
        if want_nodes {
            env.tree.children(owner_node, &mut owned_children);
        }
        (&owned_children, &[])
    };

    // Fast path: node-only child/field edges avoid allocating `DirectItem` and `tokens`.
    if want_nodes && !want_tokens {
        return eval_node_only_children(
            env,
            owner_node,
            owner_facts,
            ChildSlice {
                nodes: children,
                facts: cached_facts,
            },
            required_field,
            edge,
            acc,
        );
    }

    let token_selection = if edge.target.uses_index == Flag::Raised {
        TokenSelection::All
    } else {
        edge.target.kind_mask
    };
    let items = collect_direct_items(
        env.tree,
        owner_node,
        children,
        required_field,
        edge.target.element,
        token_selection,
    );

    let base_ancestors = env.extra_ancestors.len();
    env.extra_ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });
    let loop_status = eval_direct_items(env, owner_node, children, items, edge, acc);
    env.extra_ancestors.truncate(base_ancestors);
    loop_status
}

/// Evaluate collected direct child nodes and tokens in source order.
fn eval_direct_items<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    children: &[T::Node],
    items: Vec<DirectItem<T::Node>>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for (field_pos, item) in items.into_iter().enumerate() {
        match item {
            DirectItem::Token(tok) => {
                let cand = Candidate::Token {
                    owner: owner_node,
                    token: tok,
                    id: canonical_id(tok.span, tok.kind),
                    field_index: Count(field_pos),
                };
                if matches_local(env.source, env.line_starts, cand, &edge.target)? {
                    let mut child_env = EvalEnv {
                        tree: env.tree,
                        source: env.source,
                        line_starts: env.line_starts,
                        base_ancestors: env.base_ancestors,
                        extra_ancestors: env.extra_ancestors,
                        root_node: env.root_node,
                        root_children: env.root_children,
                        root_child_facts: env.root_child_facts,
                        root_children_valid: env.root_children_valid,
                        siblings: children,
                        sibling_index: 0,
                    };
                    eval_candidate_into_acc(&mut child_env, cand, &edge.target, acc)?;
                }
            }
            DirectItem::Node {
                node: child_node,
                facts: child_facts,
                child_idx,
            } => {
                let target = ChildTarget {
                    node: child_node,
                    facts: child_facts,
                    child_idx,
                    field_pos,
                };
                eval_child_node(env, children, target, edge, acc)?;
            }
        }
        if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
            break;
        }
    }
    Ok(())
}

/// Borrowed direct child nodes paired with optional preloaded `NodeFacts`.
#[derive(Clone, Copy)]
struct ChildSlice<'a, Node> {
    /// Direct child handles in grammar order.
    nodes: &'a [Node],
    /// Preloaded facts parallel to `nodes` (empty when not preloaded).
    facts: &'a [NodeFacts],
}

/// Fast path for node-only `Child`/`Field` edges without allocating `DirectItem` or querying tokens.
fn eval_node_only_children<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    owner_facts: NodeFacts,
    children: ChildSlice<'_, T::Node>,
    required_field: FieldFilter,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let facts_of = |idx: usize, node: T::Node| -> NodeFacts {
        children
            .facts
            .get(idx)
            .copied()
            .unwrap_or_else(|| env.tree.node(node))
    };
    let base_ancestors = env.extra_ancestors.len();
    env.extra_ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });
    if edge.seal == Seal::Last {
        let mut field_pos = children
            .nodes
            .iter()
            .enumerate()
            .filter(|&(idx, &node)| {
                required_field.accepts(facts_of(idx, node).field) == Flag::Raised
            })
            .count();
        for (child_idx, &child_node) in children.nodes.iter().enumerate().rev() {
            let child_facts = facts_of(child_idx, child_node);
            if required_field.accepts(child_facts.field) == Flag::Lowered {
                continue;
            }
            field_pos = field_pos.saturating_sub(1);
            let target = ChildTarget {
                node: child_node,
                facts: child_facts,
                child_idx,
                field_pos,
            };
            if let Err(err) = eval_child_node(env, children.nodes, target, edge, acc) {
                env.extra_ancestors.truncate(base_ancestors);
                return Err(err);
            }
            if acc.count() != 0 {
                break;
            }
        }
    } else {
        let mut field_pos = 0_usize;
        for (child_idx, &child_node) in children.nodes.iter().enumerate() {
            let child_facts = facts_of(child_idx, child_node);
            if required_field.accepts(child_facts.field) == Flag::Lowered {
                continue;
            }
            let target = ChildTarget {
                node: child_node,
                facts: child_facts,
                child_idx,
                field_pos,
            };
            field_pos += 1;
            if let Err(err) = eval_child_node(env, children.nodes, target, edge, acc) {
                env.extra_ancestors.truncate(base_ancestors);
                return Err(err);
            }
            if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
                break;
            }
        }
    }
    env.extra_ancestors.truncate(base_ancestors);
    Ok(())
}

/// Direct AST child metadata passed to `eval_child_node`.
#[derive(Clone, Copy)]
struct ChildTarget<Node> {
    /// Child node handle.
    node: Node,
    /// Structural facts of `node`.
    facts: NodeFacts,
    /// Index of `node` inside its parent's child vector.
    child_idx: usize,
    /// Zero-based position inside the matched field list.
    field_pos: usize,
}

/// Evaluate one direct AST child (yielding every prefix 0, 1, 2... along `Through(Wrapper)`).
fn eval_child_node<T>(
    env: &mut EvalEnv<'_, T>,
    children: &[T::Node],
    target: ChildTarget<T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let base_ancestors = env.extra_ancestors.len();
    let mut current = target.node;
    let mut facts = target.facts;
    let mut cur_idx = target.child_idx;
    let mut owned_siblings: Vec<T::Node> = Vec::new();
    let mut next_buf: Vec<T::Node> = Vec::new();

    loop {
        let cur_siblings: &[T::Node] = if owned_siblings.is_empty() {
            children
        } else {
            &owned_siblings
        };
        let cand = Candidate::Node {
            node: current,
            facts,
            id: canonical_id(facts.span, facts.kind),
            field_index: Count(target.field_pos),
        };
        if matches_local(env.source, env.line_starts, cand, &edge.target)? {
            let mut child_env = EvalEnv {
                tree: env.tree,
                source: env.source,
                line_starts: env.line_starts,
                base_ancestors: env.base_ancestors,
                extra_ancestors: env.extra_ancestors,
                root_node: env.root_node,
                root_children: env.root_children,
                root_child_facts: env.root_child_facts,
                root_children_valid: env.root_children_valid,
                siblings: cur_siblings,
                sibling_index: cur_idx,
            };
            let status = eval_candidate_into_acc(&mut child_env, cand, &edge.target, acc);
            if let Err(err) = status {
                env.extra_ancestors.truncate(base_ancestors);
                return Err(err);
            }
            if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
                break;
            }
        }

        let EdgePath::Through(wrapper) = &edge.through else {
            break;
        };
        if facts.kind != wrapper.kind {
            break;
        }
        next_buf.clear();
        env.tree.children(current, &mut next_buf);
        let Some((pos, &next_node)) = next_buf
            .iter()
            .enumerate()
            .find(|(_, child)| env.tree.node(**child).field == wrapper.field)
        else {
            break;
        };
        env.extra_ancestors.push(AncestorFrame {
            node: current,
            facts,
        });
        std::mem::swap(&mut owned_siblings, &mut next_buf);
        cur_idx = pos;
        current = next_node;
        facts = env.tree.node(next_node);
    }

    env.extra_ancestors.truncate(base_ancestors);
    Ok(())
}

/// Iterative descendant cursor frame.
struct DescFrame<Node> {
    /// Direct children at this level.
    siblings: Vec<Node>,
    /// Next child index to inspect.
    next: usize,
}

/// Pull proper descendants (nodes and/or direct tokens) iteratively, honoring `Outside(stops)`.
fn eval_descendant_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Candidate::Node {
        node: owner_node,
        facts: owner_facts,
        ..
    } = owner
    else {
        return Ok(());
    };
    let stops: &[KindBits] = match &edge.through {
        EdgePath::Outside(list) => list,
        EdgePath::Direct | EdgePath::Through(_) => &[],
    };
    let want_nodes = edge.target.element != MatchElement::Token;
    let want_tokens = edge.target.element != MatchElement::Node;

    let base_ancestors = env.extra_ancestors.len();
    env.extra_ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });

    if want_tokens {
        eval_direct_tokens(env, owner_node, owner_facts.span, edge, acc)?;
        if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
            env.extra_ancestors.truncate(base_ancestors);
            return Ok(());
        }
    }

    let mut initial = Vec::new();
    env.tree.children(owner_node, &mut initial);
    if initial.is_empty() {
        env.extra_ancestors.truncate(base_ancestors);
        return Ok(());
    }
    let mut stack = vec![DescFrame {
        siblings: initial,
        next: 0,
    }];

    while let Some(top) = stack.last_mut() {
        if top.next >= top.siblings.len() {
            let _popped = stack.pop();
            let _anc = env.extra_ancestors.pop();
            continue;
        }
        let idx = top.next;
        top.next += 1;
        let child = *top.siblings.get(idx).ok_or(WalkError::Library)?;
        let facts = env.tree.node(child);
        if stops.contains(&facts.kind) {
            continue;
        }
        if want_nodes
            && eval_descendant_node(env, child, facts, &top.siblings, idx, edge, acc)?
                == Flag::Raised
        {
            env.extra_ancestors.truncate(base_ancestors);
            return Ok(());
        }
        if !want_tokens
            && let TokenSelection::Only(mask) = edge.descend_mask
            && mask.contains(facts.kind) == Flag::Lowered
        {
            continue;
        }
        let mut grand = Vec::new();
        env.tree.children(child, &mut grand);
        if want_tokens || !grand.is_empty() {
            env.extra_ancestors
                .push(AncestorFrame { node: child, facts });
            if want_tokens {
                eval_direct_tokens(env, child, facts.span, edge, acc)?;
                if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
                    env.extra_ancestors.truncate(base_ancestors);
                    return Ok(());
                }
            }
            if grand.is_empty() {
                let _anc = env.extra_ancestors.pop();
            } else {
                stack.push(DescFrame {
                    siblings: grand,
                    next: 0,
                });
            }
        }
    }

    env.extra_ancestors.truncate(base_ancestors);
    Ok(())
}

/// Evaluate one descendant AST node and return `Flag::Raised` when the edge may stop early.
fn eval_descendant_node<T>(
    env: &mut EvalEnv<'_, T>,
    child: T::Node,
    facts: NodeFacts,
    siblings: &[T::Node],
    idx: usize,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let cand = Candidate::Node {
        node: child,
        facts,
        id: canonical_id(facts.span, facts.kind),
        field_index: Count(idx),
    };
    if matches_local(env.source, env.line_starts, cand, &edge.target)? {
        let mut desc_env = EvalEnv {
            tree: env.tree,
            source: env.source,
            line_starts: env.line_starts,
            base_ancestors: env.base_ancestors,
            extra_ancestors: env.extra_ancestors,
            root_node: env.root_node,
            root_children: env.root_children,
            root_child_facts: env.root_child_facts,
            root_children_valid: env.root_children_valid,
            siblings,
            sibling_index: idx,
        };
        eval_candidate_into_acc(&mut desc_env, cand, &edge.target, acc)?;
        if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
            return Ok(Flag::Raised);
        }
    }
    Ok(Flag::Lowered)
}

/// Evaluate direct lexical tokens owned by `owner_node` (assuming `owner_node` is top of ancestors).
fn eval_direct_tokens<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    owner_span: ByteSpan,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if span_has_required_needle(env.source, owner_span, &edge.target.required_needle)?
        == Flag::Lowered
    {
        return Ok(());
    }
    let token_selection = if edge.target.uses_index == Flag::Raised {
        TokenSelection::All
    } else {
        edge.target.kind_mask
    };
    let mut tokens = Vec::new();
    env.tree.tokens(owner_node, token_selection, &mut tokens);
    for (idx, token) in tokens.into_iter().enumerate() {
        let cand = Candidate::Token {
            owner: owner_node,
            token,
            id: canonical_id(token.span, token.kind),
            field_index: Count(idx),
        };
        if matches_local(env.source, env.line_starts, cand, &edge.target)? {
            let mut tok_env = EvalEnv {
                tree: env.tree,
                source: env.source,
                line_starts: env.line_starts,
                base_ancestors: env.base_ancestors,
                extra_ancestors: env.extra_ancestors,
                root_node: env.root_node,
                root_children: env.root_children,
                root_child_facts: env.root_child_facts,
                root_children_valid: env.root_children_valid,
                siblings: &[],
                sibling_index: 0,
            };
            eval_candidate_into_acc(&mut tok_env, cand, &edge.target, acc)?;
            if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
                break;
            }
        }
    }
    Ok(())
}

/// Resolve sibling context for an ancestor node by querying its grandparent on demand.
fn resolve_siblings<T>(
    tree: &T,
    base_ancestors: &[AncestorFrame<T::Node>],
    extra_ancestors: &[AncestorFrame<T::Node>],
    target: T::Node,
) -> (Vec<T::Node>, usize)
where
    T: SyntaxTreeServicePort,
{
    let Some(grandparent) = extra_ancestors.last().or_else(|| base_ancestors.last()) else {
        return (vec![target], 0);
    };
    let mut siblings = Vec::new();
    tree.children(grandparent.node, &mut siblings);
    let idx = siblings
        .iter()
        .position(|&item| item == target)
        .unwrap_or(0);
    (siblings, idx)
}

/// Evaluate `Navigation::Parent` directly from the split ancestor stack (zero copy).
fn eval_parent_axis<T>(
    env: &mut EvalEnv<'_, T>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Some(parent) = env.last_ancestor() else {
        return Ok(());
    };
    let cand = Candidate::Node {
        node: parent.node,
        facts: parent.facts,
        id: canonical_id(parent.facts.span, parent.facts.kind),
        field_index: Count(0),
    };
    if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
        return Ok(());
    }
    let (popped, base_slice) = if let Some(frame) = env.extra_ancestors.pop() {
        (Some(frame), env.base_ancestors)
    } else {
        let len = env.base_ancestors.len().saturating_sub(1);
        (None, env.base_ancestors.get(..len).unwrap_or(&[]))
    };
    let (parent_siblings, parent_idx) =
        resolve_siblings(env.tree, base_slice, env.extra_ancestors, parent.node);
    let mut parent_env = EvalEnv {
        tree: env.tree,
        source: env.source,
        line_starts: env.line_starts,
        base_ancestors: base_slice,
        extra_ancestors: env.extra_ancestors,
        root_node: env.root_node,
        root_children: env.root_children,
        root_child_facts: env.root_child_facts,
        root_children_valid: env.root_children_valid,
        siblings: &parent_siblings,
        sibling_index: parent_idx,
    };
    let status = eval_candidate_into_acc(&mut parent_env, cand, &edge.target, acc);
    if let Some(frame) = popped {
        env.extra_ancestors.push(frame);
    }
    status
}

/// Evaluate one ancestor frame against `edge.target` with its remaining ancestor stack.
fn eval_one_ancestor<T>(
    env: &mut EvalEnv<'_, T>,
    base_slice: &[AncestorFrame<T::Node>],
    frame: AncestorFrame<T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let cand = Candidate::Node {
        node: frame.node,
        facts: frame.facts,
        id: canonical_id(frame.facts.span, frame.facts.kind),
        field_index: Count(0),
    };
    if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
        return Ok(Flag::Lowered);
    }
    let (anc_siblings, anc_idx) =
        resolve_siblings(env.tree, base_slice, env.extra_ancestors, frame.node);
    let mut anc_env = EvalEnv {
        tree: env.tree,
        source: env.source,
        line_starts: env.line_starts,
        base_ancestors: base_slice,
        extra_ancestors: env.extra_ancestors,
        root_node: env.root_node,
        root_children: env.root_children,
        root_child_facts: env.root_child_facts,
        root_children_valid: env.root_children_valid,
        siblings: &anc_siblings,
        sibling_index: anc_idx,
    };
    eval_candidate_into_acc(&mut anc_env, cand, &edge.target, acc)?;
    Ok(Flag::Raised)
}

/// Evaluate `Navigation::Ancestor` or `Navigation::Nearest` directly from the split ancestor stack.
fn eval_ancestor_axis<T>(
    env: &mut EvalEnv<'_, T>,
    edge: &CompiledEdge,
    nearest_only: Flag,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut popped = Vec::new();
    let mut stop = Flag::Lowered;
    while let Some(frame) = env.extra_ancestors.pop() {
        popped.push(frame);
        let kind_matches = match edge.target.kind_mask {
            TokenSelection::All => Flag::Raised,
            TokenSelection::Only(mask) => mask.contains(frame.facts.kind),
        };
        if let Err(err) = eval_one_ancestor(env, env.base_ancestors, frame, edge, acc) {
            while let Some(restored) = popped.pop() {
                env.extra_ancestors.push(restored);
            }
            return Err(err);
        }
        if (matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0)
            || (nearest_only == Flag::Raised && kind_matches == Flag::Raised)
        {
            stop = Flag::Raised;
            break;
        }
    }
    if stop == Flag::Lowered {
        for idx in (0..env.base_ancestors.len()).rev() {
            let Some(&frame) = env.base_ancestors.get(idx) else {
                break;
            };
            let base_slice = env.base_ancestors.get(..idx).unwrap_or(&[]);
            let kind_matches = match edge.target.kind_mask {
                TokenSelection::All => Flag::Raised,
                TokenSelection::Only(mask) => mask.contains(frame.facts.kind),
            };
            if let Err(err) = eval_one_ancestor(env, base_slice, frame, edge, acc) {
                while let Some(restored) = popped.pop() {
                    env.extra_ancestors.push(restored);
                }
                return Err(err);
            }
            if (matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0)
                || (nearest_only == Flag::Raised && kind_matches == Flag::Raised)
            {
                break;
            }
        }
    }
    while let Some(restored) = popped.pop() {
        env.extra_ancestors.push(restored);
    }
    Ok(())
}

/// Evaluate `Prev`, `Prior`, `Next`, `After`, `Before`, and `Leading` over unified direct siblings.
fn eval_sibling_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Some(parent) = env.last_ancestor() else {
        return Ok(());
    };

    // Fast path for node-only `After`/`Before` when `owner` is already a `Node`:
    // zero token queries needed!
    if matches!(edge.navigation, Navigation::After | Navigation::Before)
        && edge.target.element == MatchElement::Node
        && matches!(owner, Candidate::Node { .. })
    {
        return eval_node_only_siblings(env, edge, acc);
    }

    // Unified source-ordered sequence of parent's direct AST children + direct tokens.
    let mut owned_siblings = Vec::new();
    let siblings: &[T::Node] =
        if matches!(owner, Candidate::Node { .. }) && !env.siblings.is_empty() {
            env.siblings
        } else {
            env.tree.children(parent.node, &mut owned_siblings);
            &owned_siblings
        };

    let mut tokens = Vec::new();
    env.tree
        .tokens(parent.node, TokenSelection::All, &mut tokens);

    let mut items: Vec<DirectItem<T::Node>> = Vec::with_capacity(siblings.len() + tokens.len());
    for (child_idx, &node) in siblings.iter().enumerate() {
        items.push(DirectItem::Node {
            node,
            facts: env.tree.node(node),
            child_idx,
        });
    }
    for tok in tokens {
        items.push(DirectItem::Token(tok));
    }
    items.sort_by_key(DirectItem::start);

    let Some(pos) = items.iter().position(|item| match (item, owner) {
        (DirectItem::Node { node, .. }, Candidate::Node { node: target, .. }) => *node == target,
        (DirectItem::Token(tok), Candidate::Token { token: target, .. }) => {
            tok.span == target.span && tok.kind == target.kind
        }
        _ => false,
    }) else {
        return Ok(());
    };

    let selected = select_sibling_indices(&items, pos, edge.navigation);
    eval_selected_siblings(env, parent.node, siblings, &items, &selected, edge, acc)
}

/// Fast path for node-only `After`/`Before` sibling scans without querying lexical tokens.
fn eval_node_only_siblings<T>(
    env: &mut EvalEnv<'_, T>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let range = if edge.navigation == Navigation::After {
        0..env.sibling_index
    } else {
        (env.sibling_index + 1).min(env.siblings.len())..env.siblings.len()
    };
    if edge.seal == Seal::Last {
        for sib_idx in range.rev() {
            if eval_one_node_sibling(env, sib_idx, edge, acc)? == Flag::Raised && acc.count() != 0 {
                break;
            }
        }
        return Ok(());
    }
    for sib_idx in range {
        if eval_one_node_sibling(env, sib_idx, edge, acc)? == Flag::Raised
            && matches!(edge.seal, Seal::Absent | Seal::First)
            && acc.count() != 0
        {
            break;
        }
    }
    Ok(())
}

/// Evaluate one AST sibling node at `sib_idx` against `edge.target`.
fn eval_one_node_sibling<T>(
    env: &mut EvalEnv<'_, T>,
    sib_idx: usize,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let sib_node = *env.siblings.get(sib_idx).ok_or(WalkError::Library)?;
    let facts = env.tree.node(sib_node);
    let cand = Candidate::Node {
        node: sib_node,
        facts,
        id: canonical_id(facts.span, facts.kind),
        field_index: Count(sib_idx),
    };
    if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
        return Ok(Flag::Lowered);
    }
    let mut sib_env = EvalEnv {
        tree: env.tree,
        source: env.source,
        line_starts: env.line_starts,
        base_ancestors: env.base_ancestors,
        extra_ancestors: env.extra_ancestors,
        root_node: env.root_node,
        root_children: env.root_children,
        root_child_facts: env.root_child_facts,
        root_children_valid: env.root_children_valid,
        siblings: env.siblings,
        sibling_index: sib_idx,
    };
    eval_candidate_into_acc(&mut sib_env, cand, &edge.target, acc)?;
    Ok(Flag::Raised)
}

/// Select source-ordered sibling indices matching `navigation` relative to `pos`.
fn select_sibling_indices<Node>(
    items: &[DirectItem<Node>],
    pos: usize,
    navigation: Navigation,
) -> Vec<usize> {
    let mut selected = Vec::new();
    match navigation {
        Navigation::Prev => {
            if let Some(prev) = pos.checked_sub(1) {
                selected.push(prev);
            }
        }
        Navigation::Prior => {
            if let Some(prev) = (0..pos).rev().find(|&idx| {
                items.get(idx).is_some_and(|item| match item {
                    DirectItem::Node { .. } => true,
                    DirectItem::Token(tok) => tok.significance == TokenSignificance::Significant,
                })
            }) {
                selected.push(prev);
            }
        }
        Navigation::Leading => {
            for idx in (0..pos).rev() {
                if let Some(DirectItem::Token(tok)) = items.get(idx)
                    && tok.significance == TokenSignificance::Trivia
                {
                    selected.push(idx);
                } else {
                    break;
                }
            }
            selected.reverse();
        }
        Navigation::Next => {
            if pos + 1 < items.len() {
                selected.push(pos + 1);
            }
        }
        Navigation::After => selected.extend(0..pos),
        Navigation::Before => selected.extend((pos + 1)..items.len()),
        Navigation::Field(_)
        | Navigation::Child
        | Navigation::Descendant
        | Navigation::Parent
        | Navigation::Ancestor
        | Navigation::Nearest => {}
    }
    selected
}

/// Evaluate each selected sibling index against `edge.target`.
fn eval_selected_siblings<T>(
    env: &mut EvalEnv<'_, T>,
    parent_node: T::Node,
    siblings: &[T::Node],
    items: &[DirectItem<T::Node>],
    selected: &[usize],
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let want_nodes = edge.target.element != MatchElement::Token;
    let want_tokens = edge.target.element != MatchElement::Node;
    for &item_idx in selected {
        let Some(item) = items.get(item_idx) else {
            continue;
        };
        match *item {
            DirectItem::Node {
                node: sib_node,
                facts,
                child_idx,
            } => {
                if !want_nodes || edge.navigation == Navigation::Leading {
                    continue;
                }
                let cand = Candidate::Node {
                    node: sib_node,
                    facts,
                    id: canonical_id(facts.span, facts.kind),
                    field_index: Count(child_idx),
                };
                if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
                    continue;
                }
                let mut sib_env = EvalEnv {
                    tree: env.tree,
                    source: env.source,
                    line_starts: env.line_starts,
                    base_ancestors: env.base_ancestors,
                    extra_ancestors: env.extra_ancestors,
                    root_node: env.root_node,
                    root_children: env.root_children,
                    root_child_facts: env.root_child_facts,
                    root_children_valid: env.root_children_valid,
                    siblings,
                    sibling_index: child_idx,
                };
                eval_candidate_into_acc(&mut sib_env, cand, &edge.target, acc)?;
            }
            DirectItem::Token(tok) => {
                if !want_tokens && edge.navigation != Navigation::Leading {
                    continue;
                }
                let cand = Candidate::Token {
                    owner: parent_node,
                    token: tok,
                    id: canonical_id(tok.span, tok.kind),
                    field_index: Count(item_idx),
                };
                if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
                    continue;
                }
                let mut sib_env = EvalEnv {
                    tree: env.tree,
                    source: env.source,
                    line_starts: env.line_starts,
                    base_ancestors: env.base_ancestors,
                    extra_ancestors: env.extra_ancestors,
                    root_node: env.root_node,
                    root_children: env.root_children,
                    root_child_facts: env.root_child_facts,
                    root_children_valid: env.root_children_valid,
                    siblings,
                    sibling_index: 0,
                };
                eval_candidate_into_acc(&mut sib_env, cand, &edge.target, acc)?;
            }
        }
        if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
            break;
        }
    }
    Ok(())
}

/// Lazily build line-start byte offsets and return the one-based start line of `offset`.
fn start_line(source: &[u8], starts: &mut Vec<usize>, offset: usize) -> usize {
    if starts.is_empty() {
        starts.push(0);
        for (idx, &byte) in source.iter().enumerate() {
            if byte == b'\n' {
                starts.push(idx + 1);
            }
        }
    }
    starts.partition_point(|&line_start| line_start <= offset)
}
