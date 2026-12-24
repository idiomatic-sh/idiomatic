//! Stateless direct-pull evaluation of `CompiledShape` over `SyntaxTreeServicePort`.

use super::interface::{MatcherServicePort, NodeContext};
use crate::direct_match::schema::{
    BoundNode, BoundSlot, CapturePattern, CompiledEdge, CompiledShape, LineExact, SourceExact,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgePath, MatchElement, Navigation, Seal, Wrapper,
};

/// Stateless direct-pull matcher service.
pub(super) struct MatcherService;

/// Either a live AST production or a pulled lexical token candidate.
#[derive(Clone, Copy)]
enum Candidate<Node> {
    /// Live AST production with its cached structural facts and sibling frame context.
    Node {
        /// Zero-copy native handle.
        node: Node,
        /// Cached structural facts.
        facts: NodeFacts,
        /// Preorder or synthetic element ID.
        id: u32,
        /// Zero-based position inside the matched field list.
        field_index: Count,
    },
    /// Lexical leaf token inside a parent span.
    Token {
        /// Token vocabulary kind and byte span.
        token: SyntaxToken,
        /// Synthetic leaf identity (byte start).
        id: u32,
        /// Zero-based position inside the matched field list.
        field_index: Count,
    },
}

impl<Node: Copy> Candidate<Node> {
    /// Vocabulary kind of this candidate.
    fn kind(self) -> KindBits {
        match self {
            Self::Node { facts, .. } => facts.kind,
            Self::Token { token, .. } => token.kind,
        }
    }

    /// Operator tag of this candidate (always `Absent` for lexical leaves).
    fn tag(self) -> OperatorTag {
        match self {
            Self::Node { facts, .. } => facts.tag,
            Self::Token { .. } => OperatorTag::Absent,
        }
    }

    /// Source byte span of this candidate.
    fn span(self) -> ByteSpan {
        match self {
            Self::Node { facts, .. } => facts.span,
            Self::Token { token, .. } => token.span,
        }
    }

    /// Element identity of this candidate.
    fn id(self) -> u32 {
        match self {
            Self::Node { id, .. } | Self::Token { id, .. } => id,
        }
    }

    /// Zero-based field position of this candidate.
    fn field_index(self) -> Count {
        match self {
            Self::Node { field_index, .. } | Self::Token { field_index, .. } => field_index,
        }
    }

    /// Underlying `BoundNode` handle (`Node` for productions, `Leaf` for tokens).
    fn bound_node(self) -> BoundNode<Node> {
        match self {
            Self::Node { node, .. } => BoundNode::Node(node),
            Self::Token { .. } => BoundNode::Leaf,
        }
    }
}

/// Borrowed navigation environment for a nested shape evaluation.
struct EvalEnv<'a, T: SyntaxTreeServicePort> {
    /// Read-only native syntax tree.
    tree: &'a T,
    /// Original file bytes.
    source: &'a [u8],
    /// Lazily populated byte offsets of line starts.
    line_starts: &'a mut Vec<usize>,
    /// Open ancestors above the current candidate.
    ancestors: Vec<AncestorFrame<T::Node>>,
    /// Direct siblings of the current candidate's parent.
    siblings: Vec<T::Node>,
    /// Index of the current candidate inside `siblings` (when known).
    sibling_index: usize,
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
        let root_id = u32::try_from(ctx.preorder_id.0).unwrap_or(u32::MAX);
        let candidate = Candidate::Node {
            node,
            facts,
            id: root_id,
            field_index: Count(0),
        };
        if !matches_local(ctx.source, ctx.line_starts, candidate, shape)? {
            return Ok(());
        }
        let mut env = EvalEnv {
            tree: ctx.tree,
            source: ctx.source,
            line_starts: ctx.line_starts,
            ancestors: ctx.ancestors.to_vec(),
            siblings: ctx.siblings.to_vec(),
            sibling_index: ctx.sibling_index.0,
        };
        let mut rows = Vec::new();
        eval_shape(&mut env, candidate, shape, &mut rows)?;
        out.extend(rows);
        Ok(())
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
            token,
            id: u32::from(token.span.start),
            field_index: Count(0),
        };
        if !matches_local(ctx.source, ctx.line_starts, candidate, shape)? {
            return Ok(());
        }
        let mut ancestors = Vec::with_capacity(ctx.ancestors.len() + 1);
        ancestors.extend_from_slice(ctx.ancestors);
        ancestors.push(owner);
        let mut env = EvalEnv {
            tree: ctx.tree,
            source: ctx.source,
            line_starts: ctx.line_starts,
            ancestors,
            siblings: Vec::new(),
            sibling_index: 0,
        };
        let mut rows = Vec::new();
        eval_shape(&mut env, candidate, shape, &mut rows)?;
        out.extend(rows);
        Ok(())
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
    if !shape.kinds.is_empty() && !shape.kinds.contains(&candidate.kind()) {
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

/// Evaluate `shape` (after `matches_local` already passed) and emit all surviving binding rows.
fn eval_shape<T>(
    env: &mut EvalEnv<'_, T>,
    candidate: Candidate<T::Node>,
    shape: &CompiledShape,
    out: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut rows = initial_bindings(env.source, candidate, shape)?;
    if rows.is_empty() {
        return Ok(());
    }

    for edge in &shape.edges {
        let mut witnesses: Vec<Vec<BoundSlot<T::Node>>> = Vec::new();
        let mut count = 0_usize;
        eval_edge(env, candidate, edge, &mut count, &mut witnesses)?;
        if !seal_accepts(edge.seal, count) {
            return Ok(());
        }
        let selected: Vec<Vec<BoundSlot<T::Node>>> = match edge.seal {
            Seal::First => witnesses.into_iter().take(1).collect(),
            Seal::Last => witnesses.into_iter().last().into_iter().collect(),
            Seal::Absent => Vec::new(),
            Seal::Exists | Seal::Count(_) | Seal::MoreThan(_) => witnesses,
        };
        if !selected.is_empty() && selected.iter().any(|row| !row.is_empty()) {
            let mut combined = Vec::with_capacity(rows.len() * selected.len());
            for prefix in &rows {
                for suffix in &selected {
                    let mut merged = Vec::with_capacity(prefix.len() + suffix.len());
                    merged.extend_from_slice(prefix);
                    merged.extend_from_slice(suffix);
                    combined.push(merged);
                }
            }
            rows = combined;
        }
    }

    out.extend(rows);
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
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    match edge.navigation {
        Navigation::Field(field) => {
            eval_child_axis(env, owner, Some(field), edge, count, witnesses)
        }
        Navigation::Child => eval_child_axis(env, owner, None, edge, count, witnesses),
        Navigation::Descendant => eval_descendant_axis(env, owner, edge, count, witnesses),
        Navigation::Parent => eval_parent_axis(env, edge, count, witnesses),
        Navigation::Ancestor => eval_ancestor_axis(env, edge, Flag::Lowered, count, witnesses),
        Navigation::Nearest => eval_ancestor_axis(env, edge, Flag::Raised, count, witnesses),
        Navigation::Prev
        | Navigation::Prior
        | Navigation::Next
        | Navigation::After
        | Navigation::Before
        | Navigation::Leading => eval_sibling_axis(env, owner, edge, count, witnesses),
    }
}

/// Pull direct children (`Field(f)` or `Child`), unwrapping `Through(Wrapper)` if requested.
fn eval_child_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    required_field: Option<FieldCode>,
    edge: &CompiledEdge,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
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

    if edge.target.element != MatchElement::Node && required_field.is_none() {
        let mut tokens = Vec::new();
        env.tree.tokens(owner_node, &mut tokens);
        for (idx, token) in tokens.into_iter().enumerate() {
            let cand = Candidate::Token {
                token,
                id: u32::from(token.span.start),
                field_index: Count(idx),
            };
            try_witness(env, cand, &edge.target, count, witnesses)?;
        }
        if edge.target.element == MatchElement::Token {
            return Ok(());
        }
    }

    let mut children = Vec::new();
    env.tree.children(owner_node, &mut children);
    let mut matched_field_index = 0_usize;

    for (child_idx, &child_node) in children.iter().enumerate() {
        let child_facts = env.tree.node(child_node);
        if let Some(wanted) = required_field
            && child_facts.field != wanted
        {
            continue;
        }
        let field_pos = matched_field_index;
        matched_field_index += 1;

        let unwrapped = match &edge.through {
            EdgePath::Through(wrapper) => unwrap_wrapper(
                env.tree,
                child_node,
                child_facts,
                *wrapper,
                &children,
                child_idx,
            ),
            EdgePath::Direct | EdgePath::Outside(_) => UnwrappedNode {
                node: child_node,
                facts: child_facts,
                ancestors: Vec::new(),
                siblings: children.clone(),
                sibling_index: child_idx,
            },
        };

        let cand = Candidate::Node {
            node: unwrapped.node,
            facts: unwrapped.facts,
            id: u32::from(unwrapped.facts.span.start),
            field_index: Count(field_pos),
        };
        if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
            continue;
        }
        let prev_siblings = std::mem::replace(&mut env.siblings, unwrapped.siblings);
        let prev_idx = std::mem::replace(&mut env.sibling_index, unwrapped.sibling_index);
        let base_ancestors = env.ancestors.len();
        env.ancestors.push(AncestorFrame {
            node: owner_node,
            facts: owner_facts,
        });
        env.ancestors.extend(unwrapped.ancestors);

        let before = witnesses.len();
        eval_shape(env, cand, &edge.target, witnesses)?;
        if witnesses.len() > before {
            *count += 1;
        }

        env.ancestors.truncate(base_ancestors);
        env.siblings = prev_siblings;
        env.sibling_index = prev_idx;
        if matches!(edge.seal, Seal::Absent | Seal::First) && *count != 0 {
            return Ok(());
        }
    }
    Ok(())
}

/// Unwrapped node state returned by `unwrap_wrapper`.
struct UnwrappedNode<Node> {
    /// Target inner node after unwrapping zero or more wrappers.
    node: Node,
    /// Structural facts of `node`.
    facts: NodeFacts,
    /// Intermediate wrapper ancestors traversed on the way down.
    ancestors: Vec<AncestorFrame<Node>>,
    /// Direct sibling list containing `node`.
    siblings: Vec<Node>,
    /// Index of `node` inside `siblings`.
    sibling_index: usize,
}

/// Iterative descendant cursor frame.
struct DescFrame<Node> {
    /// Ancestor frames pushed for this level.
    parent_ancestors_added: usize,
    /// Direct children at this level.
    siblings: Vec<Node>,
    /// Next child index to inspect.
    next: usize,
}

/// Follow zero or more repeated `Wrapper` hops (`Through(Wrapper)`).
fn unwrap_wrapper<T>(
    tree: &T,
    mut current: T::Node,
    mut facts: NodeFacts,
    wrapper: Wrapper,
    initial_siblings: &[T::Node],
    initial_idx: usize,
) -> UnwrappedNode<T::Node>
where
    T: SyntaxTreeServicePort,
{
    let mut extras = Vec::new();
    let mut cur_siblings = initial_siblings.to_vec();
    let mut cur_idx = initial_idx;
    let mut buf = Vec::new();
    while facts.kind == wrapper.kind {
        buf.clear();
        tree.children(current, &mut buf);
        let Some((pos, &next)) = buf
            .iter()
            .enumerate()
            .find(|(_, child)| tree.node(**child).field == wrapper.field)
        else {
            break;
        };
        extras.push(AncestorFrame {
            node: current,
            facts,
        });
        cur_siblings.clone_from(&buf);
        cur_idx = pos;
        current = next;
        facts = tree.node(next);
    }
    UnwrappedNode {
        node: current,
        facts,
        ancestors: extras,
        siblings: cur_siblings,
        sibling_index: cur_idx,
    }
}

/// Pull proper descendants iteratively, honoring `EdgePath::Outside(stops)`.
fn eval_descendant_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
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

    if edge.target.element != MatchElement::Node {
        let mut tokens = Vec::new();
        env.tree.tokens(owner_node, &mut tokens);
        for (idx, token) in tokens.into_iter().enumerate() {
            let cand = Candidate::Token {
                token,
                id: u32::from(token.span.start),
                field_index: Count(idx),
            };
            try_witness(env, cand, &edge.target, count, witnesses)?;
        }
        if edge.target.element == MatchElement::Token {
            return Ok(());
        }
    }

    let base_ancestors = env.ancestors.len();
    let mut initial = Vec::new();
    env.tree.children(owner_node, &mut initial);
    if initial.is_empty() {
        return Ok(());
    }
    env.ancestors.push(AncestorFrame {
        node: owner_node,
        facts: owner_facts,
    });
    let mut stack = vec![DescFrame {
        parent_ancestors_added: 1,
        siblings: initial,
        next: 0,
    }];

    while let Some(top) = stack.last_mut() {
        if top.next >= top.siblings.len() {
            let added = top.parent_ancestors_added;
            let _popped = stack.pop();
            let keep = env.ancestors.len().saturating_sub(added);
            env.ancestors.truncate(keep);
            continue;
        }
        let idx = top.next;
        top.next += 1;
        let child = *top.siblings.get(idx).ok_or(WalkError::Library)?;
        let facts = env.tree.node(child);
        if stops.contains(&facts.kind) {
            continue;
        }
        let cand = Candidate::Node {
            node: child,
            facts,
            id: u32::from(facts.span.start),
            field_index: Count(idx),
        };
        if matches_local(env.source, env.line_starts, cand, &edge.target)? {
            let prev_siblings = std::mem::replace(&mut env.siblings, top.siblings.clone());
            let prev_idx = std::mem::replace(&mut env.sibling_index, idx);
            let before = witnesses.len();
            eval_shape(env, cand, &edge.target, witnesses)?;
            if witnesses.len() > before {
                *count += 1;
            }
            env.siblings = prev_siblings;
            env.sibling_index = prev_idx;
            if matches!(edge.seal, Seal::Absent | Seal::First) && *count != 0 {
                env.ancestors.truncate(base_ancestors);
                return Ok(());
            }
        }
        let mut grand = Vec::new();
        env.tree.children(child, &mut grand);
        if !grand.is_empty() {
            env.ancestors.push(AncestorFrame { node: child, facts });
            stack.push(DescFrame {
                parent_ancestors_added: 1,
                siblings: grand,
                next: 0,
            });
        }
    }

    env.ancestors.truncate(base_ancestors);
    Ok(())
}

/// Resolve sibling context for an ancestor node by querying its grandparent on demand.
fn resolve_siblings<T>(
    tree: &T,
    ancestors: &[AncestorFrame<T::Node>],
    target: T::Node,
) -> (Vec<T::Node>, usize)
where
    T: SyntaxTreeServicePort,
{
    let Some(grandparent) = ancestors.last() else {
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

/// Evaluate `Navigation::Parent` directly from `env.ancestors.last()`.
fn eval_parent_axis<T>(
    env: &mut EvalEnv<'_, T>,
    edge: &CompiledEdge,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Some(parent) = env.ancestors.last().copied() else {
        return Ok(());
    };
    let cand = Candidate::Node {
        node: parent.node,
        facts: parent.facts,
        id: u32::from(parent.facts.span.start),
        field_index: Count(0),
    };
    if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
        return Ok(());
    }
    let popped = env.ancestors.pop();
    let (parent_siblings, parent_idx) = resolve_siblings(env.tree, &env.ancestors, parent.node);
    let prev_siblings = std::mem::replace(&mut env.siblings, parent_siblings);
    let prev_idx = std::mem::replace(&mut env.sibling_index, parent_idx);
    let before = witnesses.len();
    eval_shape(env, cand, &edge.target, witnesses)?;
    if witnesses.len() > before {
        *count += 1;
    }
    env.siblings = prev_siblings;
    env.sibling_index = prev_idx;
    if let Some(frame) = popped {
        env.ancestors.push(frame);
    }
    Ok(())
}

/// Evaluate `Navigation::Ancestor` or `Navigation::Nearest` directly from `env.ancestors`.
fn eval_ancestor_axis<T>(
    env: &mut EvalEnv<'_, T>,
    edge: &CompiledEdge,
    nearest_only: Flag,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let saved = env.ancestors.clone();
    for depth in (0..saved.len()).rev() {
        let frame = *saved.get(depth).ok_or(WalkError::Library)?;
        let kind_matches =
            edge.target.kinds.is_empty() || edge.target.kinds.contains(&frame.facts.kind);
        let cand = Candidate::Node {
            node: frame.node,
            facts: frame.facts,
            id: u32::from(frame.facts.span.start),
            field_index: Count(0),
        };
        if matches_local(env.source, env.line_starts, cand, &edge.target)? {
            env.ancestors.truncate(depth);
            let (anc_siblings, anc_idx) = resolve_siblings(env.tree, &env.ancestors, frame.node);
            let prev_siblings = std::mem::replace(&mut env.siblings, anc_siblings);
            let prev_idx = std::mem::replace(&mut env.sibling_index, anc_idx);
            let before = witnesses.len();
            eval_shape(env, cand, &edge.target, witnesses)?;
            if witnesses.len() > before {
                *count += 1;
            }
            env.siblings = prev_siblings;
            env.sibling_index = prev_idx;
            env.ancestors.clone_from(&saved);
            if matches!(edge.seal, Seal::Absent | Seal::First) && *count != 0 {
                return Ok(());
            }
        }
        if nearest_only == Flag::Raised && kind_matches {
            break;
        }
    }
    Ok(())
}

/// Evaluate `Prev`, `Prior`, `Next`, `After`, `Before`, and `Leading` over siblings or tokens.
fn eval_sibling_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if edge.navigation == Navigation::Leading || edge.target.element != MatchElement::Node {
        eval_token_sibling_axis(env, owner, edge, count, witnesses)?;
        if edge.navigation == Navigation::Leading || edge.target.element == MatchElement::Token {
            return Ok(());
        }
    }

    let siblings = env.siblings.clone();
    let idx = env.sibling_index;
    let range: Vec<usize> = match edge.navigation {
        Navigation::Prev | Navigation::Prior => idx.checked_sub(1).into_iter().collect(),
        Navigation::Next => (idx + 1 < siblings.len())
            .then_some(idx + 1)
            .into_iter()
            .collect(),
        Navigation::After => (0..idx).collect(),
        Navigation::Before => ((idx + 1)..siblings.len()).collect(),
        Navigation::Leading
        | Navigation::Field(_)
        | Navigation::Child
        | Navigation::Descendant
        | Navigation::Parent
        | Navigation::Ancestor
        | Navigation::Nearest => Vec::new(),
    };

    let owner_span = owner.span();
    for sib_idx in range {
        let sib_node = *siblings.get(sib_idx).ok_or(WalkError::Library)?;
        let facts = env.tree.node(sib_node);
        if matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next
        ) && !sibling_adjacent(env, edge.navigation, owner_span, facts.span)
        {
            continue;
        }
        let cand = Candidate::Node {
            node: sib_node,
            facts,
            id: u32::from(facts.span.start),
            field_index: Count(sib_idx),
        };
        if !matches_local(env.source, env.line_starts, cand, &edge.target)? {
            continue;
        }
        let prev_idx = std::mem::replace(&mut env.sibling_index, sib_idx);
        let before = witnesses.len();
        eval_shape(env, cand, &edge.target, witnesses)?;
        if witnesses.len() > before {
            *count += 1;
        }
        env.sibling_index = prev_idx;
    }
    Ok(())
}

/// Check whether two adjacent AST siblings have no intervening forbidden tokens in their parent.
fn sibling_adjacent<T>(
    env: &EvalEnv<'_, T>,
    navigation: Navigation,
    owner_span: ByteSpan,
    sibling_span: ByteSpan,
) -> bool
where
    T: SyntaxTreeServicePort,
{
    let (lo, hi) = if navigation == Navigation::Next {
        (owner_span.end, sibling_span.start)
    } else {
        (sibling_span.end, owner_span.start)
    };
    if lo >= hi {
        return true;
    }
    let Some(parent) = env.ancestors.last().copied() else {
        return true;
    };
    let mut tokens = Vec::new();
    env.tree.tokens(parent.node, &mut tokens);
    for tok in tokens {
        if tok.span.start >= hi {
            break;
        }
        if tok.span.end <= lo {
            continue;
        }
        if navigation == Navigation::Prior {
            if tok.significance == TokenSignificance::Significant {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

/// Pull tokens of the enclosing parent (ONLY on surviving candidates) for token sibling axes.
fn eval_token_sibling_axis<T>(
    env: &mut EvalEnv<'_, T>,
    owner: Candidate<T::Node>,
    edge: &CompiledEdge,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    let Some(parent) = env.ancestors.last().copied() else {
        return Ok(());
    };
    let mut tokens = Vec::new();
    env.tree.tokens(parent.node, &mut tokens);
    let owner_span = owner.span();

    let mut selected = Vec::new();
    match edge.navigation {
        Navigation::Prev => {
            if let Some(tok) = tokens
                .iter()
                .rev()
                .find(|tok| tok.span.end <= owner_span.start)
            {
                selected.push(*tok);
            }
        }
        Navigation::Prior => {
            if let Some(tok) = tokens.iter().rev().find(|tok| {
                tok.span.end <= owner_span.start
                    && tok.significance == TokenSignificance::Significant
            }) {
                selected.push(*tok);
            }
        }
        Navigation::Leading => {
            for tok in tokens.iter().rev() {
                if tok.span.end > owner_span.start {
                    continue;
                }
                if tok.significance == TokenSignificance::Trivia {
                    selected.push(*tok);
                } else {
                    break;
                }
            }
            selected.reverse();
        }
        Navigation::Next => {
            if let Some(tok) = tokens.iter().find(|tok| tok.span.start >= owner_span.end) {
                selected.push(*tok);
            }
        }
        Navigation::After => {
            for tok in &tokens {
                if tok.span.end <= owner_span.start {
                    selected.push(*tok);
                }
            }
        }
        Navigation::Before => {
            for tok in &tokens {
                if tok.span.start >= owner_span.end {
                    selected.push(*tok);
                }
            }
        }
        Navigation::Field(_)
        | Navigation::Child
        | Navigation::Descendant
        | Navigation::Parent
        | Navigation::Ancestor
        | Navigation::Nearest => {}
    }

    for (idx, token) in selected.into_iter().enumerate() {
        let cand = Candidate::Token {
            token,
            id: u32::from(token.span.start),
            field_index: Count(idx),
        };
        try_witness(env, cand, &edge.target, count, witnesses)?;
    }
    Ok(())
}

/// Test a leaf candidate and record any resulting witness bindings.
fn try_witness<T>(
    env: &mut EvalEnv<'_, T>,
    cand: Candidate<T::Node>,
    target: &CompiledShape,
    count: &mut usize,
    witnesses: &mut Vec<Vec<BoundSlot<T::Node>>>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    if !matches_local(env.source, env.line_starts, cand, target)? {
        return Ok(());
    }
    let before = witnesses.len();
    eval_shape(env, cand, target, witnesses)?;
    if witnesses.len() > before {
        *count += 1;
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
