//! Stateless direct-pull evaluation of `CompiledShape` over `SyntaxTreeServicePort`.

use super::interface::{DescLevel, MatcherScratch, MatcherServicePort, NodeContext};
use crate::direct_match::schema::{
    BoundNode, BoundSlot, CapturePattern, CompiledClause, CompiledEdge, CompiledShape, HitFactors,
    LineExact, NodeIdentity, OpSpellingFilter, RequiredNeedle, SourceExact,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeOperator, OperatorTag, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
};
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

/// Optional prebuilt source-ordered union of direct child nodes and tokens of the immediate parent.
#[derive(Clone, Copy)]
enum ParentItems<'a, Node> {
    /// Not prebuilt; `eval_sibling_axis` builds on demand when needed.
    Unloaded,
    /// Prebuilt source-ordered union of direct child nodes and all direct tokens of `last_ancestor`.
    Loaded(&'a [DirectItem<Node>]),
}

/// Exact known position of the current candidate inside `ParentItems::Loaded`, preventing
/// ambiguity between identical zero-width sibling tokens at the same byte offset.
#[derive(Clone, Copy)]
enum ItemPos {
    /// Position inside `ParentItems` is not precomputed.
    Unknown,
    /// Exact zero-based index inside `ParentItems::Loaded`.
    Known(Count),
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
    /// Optional prebuilt unified sibling items of the immediate parent (eliminates O(N^2) rebuilds).
    parent_items: ParentItems<'a, T::Node>,
    /// Exact index of the current candidate inside `parent_items` when known.
    item_pos: ItemPos,
    /// Reusable per-file scratch buffers eliminating hot-loop heap allocations.
    scratch: &'a mut MatcherScratch<T::Node>,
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
        clause: &CompiledClause,
        out: &mut Vec<HitFactors<T::Node>>,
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
        if !matches_local(
            ctx.tree,
            ctx.source,
            ctx.line_starts,
            candidate,
            &clause.root,
        )? {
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
            parent_items: ParentItems::Unloaded,
            item_pos: ItemPos::Unknown,
            scratch: ctx.scratch,
        };
        if clause.equi_joins.is_empty()
            || clause.root.edges.is_empty()
            || shape_has_edge_key(&clause.root) == Flag::Raised
        {
            let mut rows = Vec::new();
            eval_shape(&mut env, candidate, &clause.root, &mut rows)?;
            out.extend(rows.into_iter().map(HitFactors::Row));
            Ok(())
        } else {
            eval_root_factored(&mut env, candidate, &clause.root, out)
        }
    }

    fn match_token_root<T>(
        &self,
        ctx: &mut NodeContext<'_, T>,
        owner: AncestorFrame<T::Node>,
        token: SyntaxToken,
        field_index: Count,
        clause: &CompiledClause,
        out: &mut Vec<HitFactors<T::Node>>,
    ) -> Result<(), WalkError>
    where
        T: SyntaxTreeServicePort,
    {
        let candidate = Candidate::Token {
            owner: owner.node,
            token,
            id: canonical_id(token.span, token.kind),
            field_index,
        };
        if !matches_local(
            ctx.tree,
            ctx.source,
            ctx.line_starts,
            candidate,
            &clause.root,
        )? {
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
            parent_items: ParentItems::Unloaded,
            item_pos: ItemPos::Unknown,
            scratch: ctx.scratch,
        };
        let status = if clause.equi_joins.is_empty()
            || clause.root.edges.is_empty()
            || shape_has_edge_key(&clause.root) == Flag::Raised
        {
            let mut rows = Vec::new();
            let res = eval_shape(&mut env, candidate, &clause.root, &mut rows);
            if res.is_ok() {
                out.extend(rows.into_iter().map(HitFactors::Row));
            }
            res
        } else {
            eval_root_factored(&mut env, candidate, &clause.root, out)
        };
        let _popped = env.extra_ancestors.pop();
        status
    }
}

/// Check O(1) operator spelling constraints via `tree.operator(node)`.
fn matches_op_spelling<T>(
    tree: &T,
    source: &[u8],
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match &shape.op_spellings {
        OpSpellingFilter::Impossible => return Ok(Flag::Lowered),
        OpSpellingFilter::Any if shape.exclude_op_spellings.is_empty() => {
            return Ok(Flag::Raised);
        }
        OpSpellingFilter::Any | OpSpellingFilter::OneOf(_) => {}
    }
    let Candidate::Node { node, .. } = candidate else {
        return Ok(Flag::Lowered);
    };
    let NodeOperator::Present { span: op_span, .. } = tree.operator(node) else {
        return Ok(Flag::Lowered);
    };
    let op_start =
        usize::try_from(u32::from(op_span.start)).map_err(|_error| WalkError::Library)?;
    let op_end = usize::try_from(u32::from(op_span.end)).map_err(|_error| WalkError::Library)?;
    let op_bytes = source.get(op_start..op_end).ok_or(WalkError::Library)?;
    if let OpSpellingFilter::OneOf(allowed) = &shape.op_spellings
        && !allowed.iter().any(|expected| expected.as_ref() == op_bytes)
    {
        return Ok(Flag::Lowered);
    }
    if shape
        .exclude_op_spellings
        .iter()
        .any(|forbidden| forbidden.as_ref() == op_bytes)
    {
        Ok(Flag::Lowered)
    } else {
        Ok(Flag::Raised)
    }
}

/// Check O(1) kind, element category, operator tag/spelling, source bytes/sets, line, line-head, and regexes.
fn matches_local<T>(
    tree: &T,
    source: &[u8],
    line_starts: &mut Vec<usize>,
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
) -> Result<bool, WalkError>
where
    T: SyntaxTreeServicePort,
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
    if matches_op_spelling(tree, source, candidate, shape)? == Flag::Lowered {
        return Ok(false);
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
    if !shape.source_one_of.is_empty()
        && !shape
            .source_one_of
            .iter()
            .all(|set| set.iter().any(|expected| expected.as_ref() == bytes))
    {
        return Ok(false);
    }
    if shape
        .exclude_source_one_of
        .iter()
        .any(|forbidden| forbidden.as_ref() == bytes)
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

/// Extract the sealed row slice from one evaluated `WitnessAcc`.
fn seal_rows<Node>(seal: Seal, acc: &WitnessAcc<Node>) -> &[Vec<BoundSlot<Node>>] {
    match seal {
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
    }
}

/// Evaluate `clause.root` in factored form for clauses with equi-joins, avoiding Cartesian blowups
/// in `matcher` so `evaluator` executes the canonical prefix-major equi-join as the single owner.
fn eval_root_factored<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
    out: &mut Vec<HitFactors<T::Node>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut columns: Vec<Vec<Vec<BoundSlot<T::Node>>>> = Vec::new();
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
        let selected = seal_rows(edge.seal, &acc);
        if !selected.is_empty() && selected.iter().any(|row| !row.is_empty()) {
            let owned = match edge.seal {
                Seal::Exists | Seal::Count(_) | Seal::MoreThan(_) => acc.rows,
                Seal::First | Seal::Last | Seal::Absent => selected.to_vec(),
            };
            columns.push(owned);
        }
    }
    let mut prefixes = initial_bindings(env.source, candidate, shape)?;
    if prefixes.is_empty() {
        return Ok(());
    }
    if columns.is_empty() {
        out.extend(prefixes.into_iter().map(HitFactors::Row));
        return Ok(());
    }
    if prefixes.len() == 1 {
        if let Some(prefix) = prefixes.pop() {
            out.push(HitFactors::Factored { prefix, columns });
        }
        return Ok(());
    }
    for prefix in prefixes {
        out.push(HitFactors::Factored {
            prefix,
            columns: columns.clone(),
        });
    }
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
        if let EdgeKey::Equal {
            sibling,
            owner,
            property,
        } = edge.key
        {
            if rows_ready == Flag::Lowered {
                rows = initial_bindings(env.source, candidate, shape)?;
                if rows.is_empty() {
                    return Ok(());
                }
                rows_ready = Flag::Raised;
            }
            rows = eval_keyed_edge(env, candidate, edge, &rows, sibling, owner, property)?;
            if rows.is_empty() {
                return Ok(());
            }
            continue;
        }
        let target_has_key = shape_has_edge_key(&edge.target);
        if target_has_key == Flag::Raised {
            if rows_ready == Flag::Lowered {
                rows = initial_bindings(env.source, candidate, shape)?;
                if rows.is_empty() {
                    return Ok(());
                }
                rows_ready = Flag::Raised;
            }
            rows = eval_edge_with_outer_keys(env, candidate, edge, &rows)?;
            if rows.is_empty() {
                return Ok(());
            }
            continue;
        }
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
        let selected = seal_rows(edge.seal, &acc);
        if !selected.is_empty() && selected.iter().any(|row| !row.is_empty()) {
            if rows_ready == Flag::Lowered {
                rows = initial_bindings(env.source, candidate, shape)?;
                if rows.is_empty() {
                    return Ok(());
                }
                rows_ready = Flag::Raised;
            }
            let mut combined = Vec::with_capacity(rows.len().saturating_mul(selected.len()));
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

/// Whether `shape` or any nested edge uses an `EdgeKey::Equal` sibling equality key.
fn shape_has_edge_key(shape: &CompiledShape) -> Flag {
    for edge in &shape.edges {
        if edge.key != EdgeKey::Unkeyed || shape_has_edge_key(&edge.target) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Scalar key evaluated on one bound slot for `EdgeKey::Equal` sibling filtering.
#[derive(PartialEq, Eq)]
enum EdgeKeyValue<'a> {
    /// Fact was absent on this node (never equals another absent node).
    Absent,
    /// Borrowed source bytes (`MatchProperty::Text`).
    Bytes(&'a [u8]),
    /// Integer coordinate (`Start`, `End`, `FieldIndex`).
    Number(i64),
    /// Non-absent provider fact (`SyntaxProperty`).
    Fact(SyntaxValue),
}

/// Evaluate an indexable `MatchProperty` on `bound` for `EdgeKey::Equal`.
fn eval_edge_key_value<'a, T>(
    tree: &T,
    source: &'a [u8],
    bound: BoundSlot<T::Node>,
    property: MatchProperty,
) -> Result<EdgeKeyValue<'a>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match property {
        MatchProperty::Text => {
            let start = usize::try_from(bound.start).map_err(|_error| WalkError::Library)?;
            let end = usize::try_from(bound.end).map_err(|_error| WalkError::Library)?;
            let slice = source.get(start..end).ok_or(WalkError::Library)?;
            Ok(EdgeKeyValue::Bytes(slice))
        }
        MatchProperty::Op => {
            let BoundNode::Node(native) = bound.node else {
                return Ok(EdgeKeyValue::Absent);
            };
            let NodeOperator::Present { span: op_span, .. } = tree.operator(native) else {
                return Ok(EdgeKeyValue::Absent);
            };
            let start = usize::try_from(u32::from(op_span.start))
                .map_err(|_error| WalkError::Library)?;
            let end =
                usize::try_from(u32::from(op_span.end)).map_err(|_error| WalkError::Library)?;
            let slice = source.get(start..end).ok_or(WalkError::Library)?;
            Ok(EdgeKeyValue::Bytes(slice))
        }
        MatchProperty::Start => Ok(EdgeKeyValue::Number(i64::from(bound.start))),
        MatchProperty::End => Ok(EdgeKeyValue::Number(i64::from(bound.end))),
        MatchProperty::FieldIndex => {
            let num = i64::try_from(bound.field_index.0).map_err(|_error| WalkError::Library)?;
            Ok(EdgeKeyValue::Number(num))
        }
        MatchProperty::Fact(prop) => {
            let value = match bound.node {
                BoundNode::Node(native) => tree.fact(native, prop)?,
                BoundNode::Token { owner, token } => tree.token_fact(owner, token, prop)?,
                BoundNode::Leaf => SyntaxValue::Absent,
            };
            if matches!(value, SyntaxValue::Absent) {
                Ok(EdgeKeyValue::Absent)
            } else {
                Ok(EdgeKeyValue::Fact(value))
            }
        }
        MatchProperty::File
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => Ok(EdgeKeyValue::Absent),
    }
}

/// Evaluate a non-keyed edge whose nested subtree contains a keyed sibling edge, threading `prefix` bindings.
fn eval_edge_with_outer_keys<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    edge: &CompiledEdge,
    prefixes: &[Vec<BoundSlot<T::Node>>],
) -> Result<Vec<Vec<BoundSlot<T::Node>>>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let collect = if edge.seal == Seal::Absent || edge.target.has_captures == Flag::Lowered {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut combined = Vec::new();
    for prefix in prefixes {
        let mark = env.scratch.key_bindings.len();
        env.scratch.key_bindings.extend_from_slice(prefix);
        let mut acc = WitnessAcc::with_mode(collect);
        let status = eval_edge(env, candidate, edge, &mut acc);
        env.scratch.key_bindings.truncate(mark);
        status?;
        if !seal_accepts(edge.seal, acc.count()) {
            continue;
        }
        if collect == Flag::Lowered {
            combined.push(prefix.clone());
            continue;
        }
        for suffix in seal_rows(edge.seal, &acc) {
            let mut merged = Vec::with_capacity(prefix.len() + suffix.len());
            merged.extend_from_slice(prefix);
            merged.extend_from_slice(suffix);
            combined.push(merged);
        }
    }
    Ok(combined)
}

/// Evaluate an `EdgeKey::Equal` sibling edge, enforcing exact key equality BEFORE quantifier sealing.
fn eval_keyed_edge<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    edge: &CompiledEdge,
    prefixes: &[Vec<BoundSlot<T::Node>>],
    sibling_slot: Count,
    owner_slot: Count,
    property: MatchProperty,
) -> Result<Vec<Vec<BoundSlot<T::Node>>>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    // Evaluate raw sibling candidates once (avoiding redundant clone on the common Seal::Exists path).
    let mut raw_acc = WitnessAcc::with_mode(Flag::Raised);
    if edge.seal == Seal::Exists {
        eval_edge(env, candidate, edge, &mut raw_acc)?;
    } else {
        let mut raw_edge = edge.clone();
        raw_edge.seal = Seal::Exists;
        eval_edge(env, candidate, &raw_edge, &mut raw_acc)?;
    }

    let mut combined = Vec::new();
    for prefix in prefixes {
        let Some(&owner_bound) = prefix
            .iter()
            .rev()
            .find(|slot| slot.slot == owner_slot)
            .or_else(|| {
                env.scratch
                    .key_bindings
                    .iter()
                    .rev()
                    .find(|slot| slot.slot == owner_slot)
            })
        else {
            return Err(WalkError::Library);
        };
        let owner_val = eval_edge_key_value(env.tree, env.source, owner_bound, property)?;
        if matches!(owner_val, EdgeKeyValue::Absent) {
            if seal_accepts(edge.seal, 0) {
                combined.push(prefix.clone());
            }
            continue;
        }
        let mut filtered = WitnessAcc::with_mode(Flag::Raised);
        for range in &raw_acc.ranges {
            let start = filtered.rows.len();
            if let Some(elem_rows) = raw_acc.rows.get(range.clone()) {
                for row in elem_rows {
                    if let Some(&sib_bound) = row.iter().find(|slot| slot.slot == sibling_slot)
                        && eval_edge_key_value(env.tree, env.source, sib_bound, property)?
                            == owner_val
                    {
                        filtered.rows.push(row.clone());
                    }
                }
            }
            filtered.finish_element(start);
        }
        if !seal_accepts(edge.seal, filtered.count()) {
            continue;
        }
        if edge.seal == Seal::Absent || edge.target.has_captures == Flag::Lowered {
            combined.push(prefix.clone());
            continue;
        }
        for suffix in seal_rows(edge.seal, &filtered) {
            let mut merged = Vec::with_capacity(prefix.len() + suffix.len());
            merged.extend_from_slice(prefix);
            merged.extend_from_slice(suffix);
            combined.push(merged);
        }
    }
    Ok(combined)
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
#[derive(Clone, Copy)]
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

/// Populate `tokens_out` with direct tokens of `owner_node`, using the per-visit root token cache
/// when `owner_node == env.root_node` and caching is enabled for the visited node's kind.
fn load_node_tokens<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    selection: TokenSelection,
    tokens_out: &mut Vec<SyntaxToken>,
) where
    T: SyntaxTreeServicePort,
{
    if owner_node == env.root_node && env.scratch.cache_root_tokens == Flag::Raised {
        if env.scratch.root_tokens_valid == Flag::Lowered {
            env.scratch.root_tokens.clear();
            env.tree.tokens(
                owner_node,
                TokenSelection::All,
                &mut env.scratch.root_tokens,
            );
            env.scratch.root_tokens_valid = Flag::Raised;
        }
        match selection {
            TokenSelection::All => tokens_out.extend_from_slice(&env.scratch.root_tokens),
            TokenSelection::Only(mask) => {
                for &tok in &env.scratch.root_tokens {
                    if mask.contains(tok.kind) == Flag::Raised {
                        tokens_out.push(tok);
                    }
                }
            }
        }
    } else {
        env.tree.tokens(owner_node, selection, tokens_out);
    }
}

/// Whether `tree` contains any token matching `shape.kinds` (always `Raised` when unconstrained).
fn tree_may_have_shape_tokens<T>(tree: &T, shape: &CompiledShape) -> Flag
where
    T: SyntaxTreeServicePort,
{
    if shape.kinds.is_empty()
        || shape
            .kinds
            .iter()
            .any(|&kind| tree.has_token_kind(kind) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect matching direct children and/or tokens of `owner_node` in source order.
fn collect_direct_items<T>(
    env: &mut EvalEnv<'_, T>,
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
            let child_facts = env.tree.node(child_node);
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
        load_node_tokens(env, owner_node, token_selection, &mut tokens);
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

    // Short-circuit token-only edges before querying `tree.tokens` if token kinds or bytes are absent.
    if !want_nodes && want_tokens {
        if tree_may_have_shape_tokens(env.tree, &edge.target) == Flag::Lowered {
            return Ok(());
        }
        if span_has_required_needle(env.source, owner_facts.span, &edge.target.required_needle)?
            == Flag::Lowered
        {
            return Ok(());
        }
    }

    let use_root_cache =
        want_nodes && owner_node == env.root_node && env.root_children_valid == Flag::Raised;
    let mut owned_children = Vec::new();
    let child_slice: ChildSlice<'_, T::Node> = if use_root_cache {
        ChildSlice::Preloaded {
            nodes: env.root_children,
            facts: env.root_child_facts,
        }
    } else {
        if want_nodes {
            env.tree.children(owner_node, &mut owned_children);
        }
        ChildSlice::NodesOnly(&owned_children)
    };

    // Fast path: node-only child/field edges avoid allocating `DirectItem` and `tokens`.
    if want_nodes && !want_tokens {
        return eval_node_only_children(
            env,
            owner_node,
            owner_facts,
            child_slice,
            required_field,
            edge,
            acc,
        );
    }
    let children = child_slice.nodes();

    let token_selection = if edge.target.uses_index == Flag::Raised {
        TokenSelection::All
    } else {
        edge.target.kind_mask
    };
    let items = collect_direct_items(
        env,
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
    let loop_status = eval_direct_items(env, owner_node, children, &items, edge, acc);
    env.extra_ancestors.truncate(base_ancestors);
    loop_status
}

/// Resolve the exact index of the `occurrence_rank`-th token matching `(span, kind)` in `items`.
fn find_token_item_pos<Node>(
    items: &[DirectItem<Node>],
    target: SyntaxToken,
    occurrence_rank: usize,
) -> ItemPos {
    let target_start = u32::from(target.span.start);
    let first = items.partition_point(|item| item.start() < target_start);
    let mut seen = 0_usize;
    if let Some(tail) = items.get(first..) {
        for (rel, item) in tail.iter().enumerate() {
            if item.start() > target_start {
                break;
            }
            if let DirectItem::Token(tok) = item
                && tok.span == target.span
                && tok.kind == target.kind
            {
                if seen == occurrence_rank {
                    return ItemPos::Known(Count(first + rel));
                }
                seen += 1;
            }
        }
    }
    ItemPos::Unknown
}

/// Build unified source-ordered direct child nodes and all direct tokens of `owner_node`.
fn build_unified_items<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    known_children: &[T::Node],
    owned_children: &mut Vec<T::Node>,
) -> Vec<DirectItem<T::Node>>
where
    T: SyntaxTreeServicePort,
{
    let siblings: &[T::Node] = if known_children.is_empty() {
        owned_children.clear();
        env.tree.children(owner_node, owned_children);
        owned_children.as_slice()
    } else {
        known_children
    };
    let mut tokens = Vec::new();
    load_node_tokens(env, owner_node, TokenSelection::All, &mut tokens);
    let mut items = Vec::with_capacity(siblings.len() + tokens.len());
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
    items
}

/// Evaluate collected direct child nodes and tokens in source order.
fn eval_direct_items<T>(
    env: &mut EvalEnv<'_, T>,
    owner_node: T::Node,
    children: &[T::Node],
    items: &[DirectItem<T::Node>],
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut lazy_children: Vec<T::Node> = Vec::new();
    let mut unified_items: Vec<DirectItem<T::Node>> = Vec::new();
    let mut unified_ready = Flag::Lowered;

    for (field_pos, &item) in items.iter().enumerate() {
        match item {
            DirectItem::Token(tok) => {
                let cand = Candidate::Token {
                    owner: owner_node,
                    token: tok,
                    id: canonical_id(tok.span, tok.kind),
                    field_index: Count(field_pos),
                };
                if matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
                    if edge.target.needs_siblings == Flag::Raised && unified_ready == Flag::Lowered
                    {
                        unified_items =
                            build_unified_items(env, owner_node, children, &mut lazy_children);
                        unified_ready = Flag::Raised;
                    }
                    let siblings_slice = if children.is_empty() {
                        lazy_children.as_slice()
                    } else {
                        children
                    };
                    let (parent_items, item_pos) = if unified_ready == Flag::Raised {
                        let rank = items
                            .get(..field_pos)
                            .unwrap_or(&[])
                            .iter()
                            .filter(|prev| {
                                matches!(
                                    prev,
                                    DirectItem::Token(prev_tok)
                                        if prev_tok.span == tok.span && prev_tok.kind == tok.kind
                                )
                            })
                            .count();
                        (
                            ParentItems::Loaded(&unified_items),
                            find_token_item_pos(&unified_items, tok, rank),
                        )
                    } else {
                        (ParentItems::Unloaded, ItemPos::Unknown)
                    };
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
                        siblings: siblings_slice,
                        sibling_index: 0,
                        parent_items,
                        item_pos,
                        scratch: env.scratch,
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

/// Borrowed direct child nodes with explicit preloaded-facts state (no silent fallback).
#[derive(Clone, Copy)]
enum ChildSlice<'a, Node> {
    /// Direct child handles paired one-to-one with preloaded `NodeFacts`.
    Preloaded {
        /// Direct child handles in grammar order.
        nodes: &'a [Node],
        /// Preloaded facts parallel to `nodes`.
        facts: &'a [NodeFacts],
    },
    /// Direct child handles whose facts are read directly from `SyntaxTreeServicePort`.
    NodesOnly(&'a [Node]),
}

impl<'a, Node> ChildSlice<'a, Node> {
    /// Borrow the underlying direct child handles.
    const fn nodes(self) -> &'a [Node] {
        match self {
            Self::Preloaded { nodes, .. } | Self::NodesOnly(nodes) => nodes,
        }
    }

    /// Resolve `NodeFacts` for child at `idx` without any silent fallback.
    fn facts_at<T>(self, tree: &T, idx: usize, node: Node) -> Result<NodeFacts, WalkError>
    where
        T: SyntaxTreeServicePort<Node = Node>,
    {
        match self {
            Self::Preloaded { facts, .. } => facts.get(idx).copied().ok_or(WalkError::Library),
            Self::NodesOnly(_) => Ok(tree.node(node)),
        }
    }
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
    let nodes = children.nodes();
    let base_ancestors = env.extra_ancestors.len();
    env.extra_ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });
    if edge.seal == Seal::Last {
        let mut field_pos = 0_usize;
        for (idx, &node) in nodes.iter().enumerate() {
            let child_facts = match children.facts_at(env.tree, idx, node) {
                Ok(facts) => facts,
                Err(err) => {
                    env.extra_ancestors.truncate(base_ancestors);
                    return Err(err);
                }
            };
            if required_field.accepts(child_facts.field) == Flag::Raised {
                field_pos += 1;
            }
        }
        for (child_idx, &child_node) in nodes.iter().enumerate().rev() {
            let child_facts = match children.facts_at(env.tree, child_idx, child_node) {
                Ok(facts) => facts,
                Err(err) => {
                    env.extra_ancestors.truncate(base_ancestors);
                    return Err(err);
                }
            };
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
            if let Err(err) = eval_child_node(env, nodes, target, edge, acc) {
                env.extra_ancestors.truncate(base_ancestors);
                return Err(err);
            }
            if acc.count() != 0 {
                break;
            }
        }
    } else {
        let mut field_pos = 0_usize;
        for (child_idx, &child_node) in nodes.iter().enumerate() {
            let child_facts = match children.facts_at(env.tree, child_idx, child_node) {
                Ok(facts) => facts,
                Err(err) => {
                    env.extra_ancestors.truncate(base_ancestors);
                    return Err(err);
                }
            };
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
            if let Err(err) = eval_child_node(env, nodes, target, edge, acc) {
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
        if matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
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
                parent_items: ParentItems::Unloaded,
                item_pos: ItemPos::Unknown,
                scratch: env.scratch,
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

/// Pull proper descendants (nodes and/or direct tokens) iteratively using flat `MatcherScratch`,
/// eliminating per-descendant heap allocations while honoring `Outside(stops)` and `skip_descend_mask`.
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

    if !want_nodes
        && want_tokens
        && tree_may_have_shape_tokens(env.tree, &edge.target) == Flag::Lowered
    {
        return Ok(());
    }

    let base_ancestors = env.extra_ancestors.len();
    let base_nodes = env.scratch.desc_nodes.len();
    let base_frames = env.scratch.desc_frames.len();
    env.extra_ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });

    let spec = DescSpec {
        owner_node,
        owner_facts,
        stops,
        want_nodes,
        want_tokens,
        base_frames,
    };
    let status = eval_descendant_loop(env, spec, edge, acc);
    env.extra_ancestors.truncate(base_ancestors);
    env.scratch.desc_nodes.truncate(base_nodes);
    env.scratch.desc_frames.truncate(base_frames);
    status
}

/// Parameters for the flat-buffer descendant DFS loop.
#[derive(Clone, Copy)]
struct DescSpec<'a, Node> {
    /// Root node whose proper descendants are searched.
    owner_node: Node,
    /// Facts of `owner_node`.
    owner_facts: NodeFacts,
    /// Stop kinds for `EdgePath::Outside`.
    stops: &'a [KindBits],
    /// Whether AST productions can match `edge.target`.
    want_nodes: bool,
    /// Whether direct lexical tokens can match `edge.target`.
    want_tokens: bool,
    /// Base frame depth in `env.scratch.desc_frames` belonging to outer calls.
    base_frames: usize,
}

/// Inner iterative loop for `eval_descendant_axis` backed by flat `MatcherScratch` buffers.
fn eval_descendant_loop<T>(
    env: &mut EvalEnv<'_, T>,
    spec: DescSpec<'_, T::Node>,
    edge: &CompiledEdge,
    acc: &mut WitnessAcc<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if spec.want_tokens {
        eval_direct_tokens(env, spec.owner_node, spec.owner_facts.span, edge, acc)?;
        if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
            return Ok(());
        }
    }

    let init_start = env.scratch.desc_nodes.len();
    env.tree
        .children(spec.owner_node, &mut env.scratch.desc_nodes);
    let init_end = env.scratch.desc_nodes.len();
    if init_start == init_end {
        return Ok(());
    }
    env.scratch.desc_frames.push(DescLevel {
        start: Count(init_start),
        end: Count(init_end),
        next: Count(init_start),
    });

    while env.scratch.desc_frames.len() > spec.base_frames {
        let Some(top) = env.scratch.desc_frames.last_mut() else {
            break;
        };
        if top.next.0 >= top.end.0 {
            let level_start = top.start.0;
            let _popped = env.scratch.desc_frames.pop();
            env.scratch.desc_nodes.truncate(level_start);
            let _anc = env.extra_ancestors.pop();
            continue;
        }
        let slot = top.next.0;
        let level_start = top.start.0;
        let level_end = top.end.0;
        let sib_idx = slot - level_start;
        top.next.0 += 1;

        let child = *env.scratch.desc_nodes.get(slot).ok_or(WalkError::Library)?;
        let facts = env.tree.node(child);
        if spec.stops.contains(&facts.kind) {
            continue;
        }
        if spec.want_nodes
            && eval_descendant_node(
                env,
                child,
                facts,
                level_start..level_end,
                sib_idx,
                edge,
                acc,
            )? == Flag::Raised
        {
            return Ok(());
        }
        if !spec.want_tokens && edge.skip_descend_mask.contains(facts.kind) == Flag::Raised {
            continue;
        }
        let grand_start = env.scratch.desc_nodes.len();
        env.tree.children(child, &mut env.scratch.desc_nodes);
        let grand_end = env.scratch.desc_nodes.len();
        if spec.want_tokens || grand_end > grand_start {
            env.extra_ancestors
                .push(AncestorFrame { node: child, facts });
            if spec.want_tokens {
                eval_direct_tokens(env, child, facts.span, edge, acc)?;
                if matches!(edge.seal, Seal::Absent | Seal::First) && acc.count() != 0 {
                    return Ok(());
                }
            }
            if grand_end == grand_start {
                let _anc = env.extra_ancestors.pop();
            } else {
                env.scratch.desc_frames.push(DescLevel {
                    start: Count(grand_start),
                    end: Count(grand_end),
                    next: Count(grand_start),
                });
            }
        }
    }
    Ok(())
}

/// Evaluate one descendant AST node and return `Flag::Raised` when the edge may stop early.
fn eval_descendant_node<T>(
    env: &mut EvalEnv<'_, T>,
    child: T::Node,
    facts: NodeFacts,
    level_range: Range<usize>,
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
    if matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
        let owned_siblings = if edge.target.needs_siblings == Flag::Raised {
            env.scratch
                .desc_nodes
                .get(level_range)
                .ok_or(WalkError::Library)?
                .to_vec()
        } else {
            Vec::new()
        };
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
            siblings: &owned_siblings,
            sibling_index: idx,
            parent_items: ParentItems::Unloaded,
            item_pos: ItemPos::Unknown,
            scratch: env.scratch,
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
    load_node_tokens(env, owner_node, token_selection, &mut tokens);
    for (idx, token) in tokens.into_iter().enumerate() {
        let cand = Candidate::Token {
            owner: owner_node,
            token,
            id: canonical_id(token.span, token.kind),
            field_index: Count(idx),
        };
        if matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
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
                parent_items: ParentItems::Unloaded,
                item_pos: ItemPos::Unknown,
                scratch: env.scratch,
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
    if !matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
        return Ok(());
    }
    let (popped, base_slice) = if let Some(frame) = env.extra_ancestors.pop() {
        (Some(frame), env.base_ancestors)
    } else {
        let len = env.base_ancestors.len().saturating_sub(1);
        (None, env.base_ancestors.get(..len).unwrap_or(&[]))
    };
    let (parent_siblings, parent_idx) = if edge.target.needs_siblings == Flag::Raised {
        resolve_siblings(env.tree, base_slice, env.extra_ancestors, parent.node)
    } else {
        (Vec::new(), 0)
    };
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
        parent_items: ParentItems::Unloaded,
        item_pos: ItemPos::Unknown,
        scratch: env.scratch,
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
    if !matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
        return Ok(Flag::Lowered);
    }
    let (anc_siblings, anc_idx) = if edge.target.needs_siblings == Flag::Raised {
        resolve_siblings(env.tree, base_slice, env.extra_ancestors, frame.node)
    } else {
        (Vec::new(), 0)
    };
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
        parent_items: ParentItems::Unloaded,
        item_pos: ItemPos::Unknown,
        scratch: env.scratch,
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
    let base_pop = env.scratch.ancestor_popped.len();
    let mut stop = Flag::Lowered;
    while let Some(frame) = env.extra_ancestors.pop() {
        env.scratch.ancestor_popped.push(frame);
        let kind_matches = match edge.target.kind_mask {
            TokenSelection::All => Flag::Raised,
            TokenSelection::Only(mask) => mask.contains(frame.facts.kind),
        };
        if let Err(err) = eval_one_ancestor(env, env.base_ancestors, frame, edge, acc) {
            while env.scratch.ancestor_popped.len() > base_pop {
                if let Some(restored) = env.scratch.ancestor_popped.pop() {
                    env.extra_ancestors.push(restored);
                }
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
                while env.scratch.ancestor_popped.len() > base_pop {
                    if let Some(restored) = env.scratch.ancestor_popped.pop() {
                        env.extra_ancestors.push(restored);
                    }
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
    while env.scratch.ancestor_popped.len() > base_pop {
        if let Some(restored) = env.scratch.ancestor_popped.pop() {
            env.extra_ancestors.push(restored);
        }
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
    let siblings: &[T::Node] = if env.siblings.is_empty() {
        env.tree.children(parent.node, &mut owned_siblings);
        &owned_siblings
    } else {
        env.siblings
    };

    let mut built_items = Vec::new();
    let items: &[DirectItem<T::Node>] = match env.parent_items {
        ParentItems::Loaded(cached) => cached,
        ParentItems::Unloaded => {
            let mut tokens = Vec::new();
            env.tree
                .tokens(parent.node, TokenSelection::All, &mut tokens);
            built_items.reserve(siblings.len() + tokens.len());
            for (child_idx, &node) in siblings.iter().enumerate() {
                built_items.push(DirectItem::Node {
                    node,
                    facts: env.tree.node(node),
                    child_idx,
                });
            }
            for tok in tokens {
                built_items.push(DirectItem::Token(tok));
            }
            built_items.sort_by_key(DirectItem::start);
            &built_items
        }
    };

    let pos =
        if let (ParentItems::Loaded(_), ItemPos::Known(exact)) = (env.parent_items, env.item_pos) {
            exact.0
        } else {
            let owner_start = u32::from(owner.span().start);
            let first = items.partition_point(|item| item.start() < owner_start);
            let Some(rel) = items.get(first..).and_then(|tail| {
                tail.iter().position(|item| match (item, owner) {
                    (DirectItem::Node { node, .. }, Candidate::Node { node: target, .. }) => {
                        *node == target
                    }
                    (DirectItem::Token(tok), Candidate::Token { token: target, .. }) => {
                        tok.span == target.span && tok.kind == target.kind
                    }
                    _ => false,
                })
            }) else {
                return Ok(());
            };
            first + rel
        };

    let selected = select_sibling_indices(items, pos, edge.navigation);
    eval_selected_siblings(env, parent.node, siblings, items, &selected, edge, acc)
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
    if !matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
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
        parent_items: env.parent_items,
        item_pos: ItemPos::Unknown,
        scratch: env.scratch,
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
                if !matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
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
                    parent_items: ParentItems::Loaded(items),
                    item_pos: ItemPos::Known(Count(item_idx)),
                    scratch: env.scratch,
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
                if !matches_local(env.tree, env.source, env.line_starts, cand, &edge.target)? {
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
                    parent_items: ParentItems::Loaded(items),
                    item_pos: ItemPos::Known(Count(item_idx)),
                    scratch: env.scratch,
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
