//! Clause metadata derivation: required kinds, exclude-in-root, order guards, and token-root meta.

use super::super::{classify, gates, trie_select};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, KeyOrderGuard};
use crate::direct_match::schema::internal::{
    AdjacentSameKind, CompiledEdge, CompiledPolicy, CompiledShape, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup, RequiredAdjacentToken};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchElement,
    MatchExtent, MatchProperty, MatchValue, Navigation, PolicyRequest, PolicyScope, Series,
    SpanBound, StructuralTest,
};
use ryo_table::table::types::Count;

/// Worklist item for unified value and window-series capture slot collection.
enum SlotWorkItem<'a> {
    /// Inspect a `MatchValue` expression node.
    Value(&'a MatchValue),
    /// Inspect a window `Series` expression node.
    Series(&'a Series),
}

/// Collects all capture slots referenced by extent, suppression policy, and condition expressions.
fn collect_extent_and_cond_slots(clause: &MatchClause) -> FxHashMap<Count, Flag> {
    let mut external = FxHashMap::default();
    external.extend([(Count(0), Flag::Raised)]);
    let add_bound = |bound: SpanBound, map: &mut FxHashMap<Count, Flag>| match bound {
        SpanBound::Start(slot)
        | SpanBound::End(slot)
        | SpanBound::LineStart(slot)
        | SpanBound::NextLine(slot) => map.extend([(slot, Flag::Raised)]),
    };
    match clause.extent {
        MatchExtent::Span(slot)
        | MatchExtent::Exclude(slot)
        | MatchExtent::ExcludeSpan(slot)
        | MatchExtent::Keyed(slot) => external.extend([(slot, Flag::Raised)]),
        MatchExtent::Bounds(lhs, rhs) => {
            add_bound(lhs, &mut external);
            add_bound(rhs, &mut external);
        }
        MatchExtent::First | MatchExtent::Single | MatchExtent::Line => {}
    }
    if let EmissionPolicy::Suppress(PolicyRequest {
        owner: PolicyScope::Binding(slot),
        ..
    }) = &clause.suppression
    {
        external.extend([(*slot, Flag::Raised)]);
    }
    let mut value_stack = Vec::with_capacity(8);
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        value_stack.push(SlotWorkItem::Value(&cond.left));
        value_stack.push(SlotWorkItem::Value(&cond.right));
    }
    while let Some(item) = value_stack.pop() {
        match item {
            SlotWorkItem::Series(series) => match series {
                Series::Start(slot) | Series::Column(slot, _) => {
                    external.extend([(*slot, Flag::Raised)]);
                }
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    value_stack.push(SlotWorkItem::Series(lhs));
                    value_stack.push(SlotWorkItem::Series(rhs));
                }
                Series::Value(inner) => value_stack.push(SlotWorkItem::Value(inner)),
            },
            SlotWorkItem::Value(cur) => match cur {
                MatchValue::Read(slot, _)
                | MatchValue::LeadingGap(slot)
                | MatchValue::TrailingGap(slot)
                | MatchValue::AncestorCount(slot, _)
                | MatchValue::ChildCount(slot, _) => external.extend([(*slot, Flag::Raised)]),
                MatchValue::Between(lhs, rhs) => {
                    external.extend([(*lhs, Flag::Raised), (*rhs, Flag::Raised)]);
                }
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    value_stack.push(SlotWorkItem::Series(series));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => value_stack.push(SlotWorkItem::Value(inner)),
                MatchValue::Tuple(items) => {
                    value_stack.extend(items.iter().map(SlotWorkItem::Value));
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    value_stack.push(SlotWorkItem::Value(lhs));
                    value_stack.push(SlotWorkItem::Value(rhs));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_) => {}
            },
        }
    }
    external
}

/// Collect `EdgeKey::Equal.sibling` slots that are never referenced outside their own key edge.
pub(super) fn collect_key_only_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut external = collect_extent_and_cond_slots(clause);
    let mut key_siblings = FxHashSet::default();
    let mut shape_stack = vec![&clause.root];
    while let Some(cur) = shape_stack.pop() {
        external.extend(cur.tests.iter().filter_map(|test| {
            if let StructuralTest::Join { other_slot, .. } = test {
                Some((*other_slot, Flag::Raised))
            } else {
                None
            }
        }));
        key_siblings.extend(cur.edges.iter().filter_map(|edge| match edge.key {
            EdgeKey::Equal { sibling, .. } => Some(sibling),
            EdgeKey::Unkeyed => None,
        }));
        external.extend(cur.edges.iter().filter_map(|edge| match edge.key {
            EdgeKey::Equal { owner, .. } => Some((owner, Flag::Raised)),
            EdgeKey::Unkeyed => None,
        }));
        shape_stack.extend(cur.edges.iter().map(|edge| &edge.target));
    }
    key_siblings.retain(|slot| !external.contains_key(slot));
    key_siblings
}

/// Returns [`Flag::Raised`] if `val` requires parent/owner syntax context at runtime.
fn value_uses_owner_context(val: &MatchValue) -> Flag {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(_, MatchProperty::Op | MatchProperty::FieldIndex)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..) => return Flag::Raised,
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Whether the current traversal path from root has remained strictly downward.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathDirection {
    /// Every edge traversed from root was `Child`, `Field(_)`, or `Descendant`.
    Downward,
    /// At least one traversed edge stepped outside the root subtree.
    Outside,
}

/// Checks whether `slot` is bound at least once in `root` and strictly via downward edges.
fn slot_bound_only_downward(root: &CompiledShape, slot: Count) -> Flag {
    let mut seen = Flag::Lowered;
    let mut outside = Flag::Lowered;
    let mut stack = vec![(root, PathDirection::Downward)];
    while let Some((shape, dir)) = stack.pop() {
        let matches_slot = match shape.capture {
            CaptureMode::Project => slot == Count(0),
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => slot == operand,
            CaptureMode::Local => false,
        };
        if matches_slot {
            seen = Flag::Raised;
            if dir == PathDirection::Outside {
                outside = Flag::Raised;
            }
        }
        stack.extend(shape.edges.iter().map(|edge| {
            let child_dir = if dir == PathDirection::Downward
                && matches!(
                    edge.navigation,
                    Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                ) {
                PathDirection::Downward
            } else {
                PathDirection::Outside
            };
            (&edge.target, child_dir)
        }));
    }
    if seen == Flag::Raised && outside == Flag::Lowered {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `slot` is bound strictly inside `root`'s subtree without expansion.
fn slot_in_root_subtree(
    root: &CompiledShape,
    slot: Count,
    conditions: &[CompiledCondition],
    or_groups: &[CompiledOrGroup],
) -> Flag {
    if slot_bound_only_downward(root, slot) == Flag::Lowered {
        return Flag::Lowered;
    }
    if conditions
        .iter()
        .chain(
            or_groups
                .iter()
                .flat_map(|group| group.0.iter())
                .flat_map(|branch| branch.iter()),
        )
        .flat_map(|cond| cond.reads.iter())
        .any(|read| {
            read.slot == slot
                && matches!(
                    read.property,
                    SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
                )
        })
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Returns a relative runtime cost rank for sorting root token regexes.
const fn regex_cost_rank(regex: &CompiledRegex) -> u8 {
    match regex {
        CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_) => 0,
        CompiledRegex::PrefixAsciiClass(_) | CompiledRegex::StartsWithOneOf(_) => 1,
        CompiledRegex::AnyAsciiOrWords(_) => 2,
        CompiledRegex::Full(_) => 3,
    }
}

/// Accumulator for required non-root node and token syntax kinds across a clause shape.
pub(super) struct RequiredKindCollector {
    /// Bitmask of single required node kinds.
    pub(super) node_mask: KindMask,
    /// Whether `node_mask` contains at least one kind.
    pub(super) node_mask_any: Flag,
    /// Bitmask of single required token kinds.
    pub(super) token_mask: KindMask,
    /// Whether `token_mask` contains at least one kind.
    pub(super) token_mask_any: Flag,
    /// Multi-kind required node disjunctions.
    pub(super) nodes: Vec<Box<[KindBits]>>,
    /// Multi-kind required token disjunctions.
    pub(super) tokens: Vec<Box<[KindBits]>>,
    /// Required adjacent duplicate token kind, if any.
    pub(super) adj_tok: RequiredAdjacentToken,
}

/// Stateful visitor recording required node and token syntax kinds without per-node linear scans.
struct ReqKindVisitor<'a, 'b> {
    /// Grammar node-only kind mask.
    node_kinds: KindMask,
    /// Deduplication set for multi-kind required node disjunctions.
    seen_nodes: FxHashSet<&'a [KindBits]>,
    /// Deduplication set for multi-kind required token disjunctions.
    seen_tokens: FxHashSet<&'a [KindBits]>,
    /// Output accumulator.
    out: &'b mut RequiredKindCollector,
}

impl<'a> ReqKindVisitor<'a, '_> {
    /// Records required AST node kinds from a node-only shape (root or non-root).
    ///
    /// Token-root, file-root, line-root, and mixed-element shapes that may match tokens
    /// are excluded so `AbsentNodeMask` (which only tracks AST node productions) never
    /// prunes a lexical or token-matching clause.
    fn record_node_shape(&mut self, shape: &'a CompiledShape) {
        if shape.kinds.is_empty() || shape.kinds.len() > 3 {
            return;
        }
        if !matches!(shape.element, MatchElement::Node | MatchElement::Element)
            || trie_select::is_node_only_target(shape, self.node_kinds) != Flag::Raised
        {
            return;
        }
        match shape.kinds.as_ref() {
            [k0] => {
                self.out.node_mask.extend([*k0]);
                self.out.node_mask_any = Flag::Raised;
            }
            [k0, k1]
                if self.out.node_mask[*k0] == Flag::Lowered
                    && self.out.node_mask[*k1] == Flag::Lowered
                    && self.seen_nodes.insert(shape.kinds.as_ref()) =>
            {
                self.out.nodes.push(Box::from([*k0, *k1]));
            }
            [k0, k1, k2]
                if self.out.node_mask[*k0] == Flag::Lowered
                    && self.out.node_mask[*k1] == Flag::Lowered
                    && self.out.node_mask[*k2] == Flag::Lowered
                    && self.seen_nodes.insert(shape.kinds.as_ref()) =>
            {
                self.out.nodes.push(Box::from([*k0, *k1, *k2]));
            }
            _ => {}
        }
    }

    /// Records required node/token kinds from a single non-root shape.
    fn record_shape(&mut self, shape: &'a CompiledShape, parent_adj_tok: Option<KindBits>) {
        if shape.kinds.is_empty() || shape.kinds.len() > 3 {
            return;
        }
        match shape.element {
            MatchElement::Node | MatchElement::Element => self.record_node_shape(shape),
            MatchElement::Token => match shape.kinds.as_ref() {
                [k0] => {
                    self.out.token_mask.extend([*k0]);
                    self.out.token_mask_any = Flag::Raised;
                    if self.out.adj_tok == RequiredAdjacentToken::Any && parent_adj_tok == Some(*k0)
                    {
                        self.out.adj_tok = RequiredAdjacentToken::Kind(*k0);
                    }
                }
                [k0, k1] if self.seen_tokens.insert(shape.kinds.as_ref()) => {
                    self.out.tokens.push(Box::from([*k0, *k1]));
                }
                [k0, k1, k2] if self.seen_tokens.insert(shape.kinds.as_ref()) => {
                    self.out.tokens.push(Box::from([*k0, *k1, *k2]));
                }
                _ => {}
            },
            MatchElement::File | MatchElement::Line => {}
        }
    }
}

/// Collects syntax kinds required by the clause root (AST node kinds only) and positive edges.
pub(super) fn collect_required_kinds(
    root: &CompiledShape,
    node_kinds: KindMask,
    out: &mut RequiredKindCollector,
) {
    let mut visitor = ReqKindVisitor {
        node_kinds,
        seen_nodes: FxHashSet::default(),
        seen_tokens: FxHashSet::default(),
        out,
    };
    visitor.record_node_shape(root);
    let mut stack: Vec<(&CompiledShape, Option<KindBits>)> = root
        .edges
        .iter()
        .rev()
        .filter(|edge| classify::pos_seal(edge.seal) == Flag::Raised)
        .map(|edge| (&edge.target, None))
        .collect();
    while let Some((cur, parent_adj_tok)) = stack.pop() {
        visitor.record_shape(cur, parent_adj_tok);
        let cur_single_tok = if cur.element == MatchElement::Token
            && let [req_kind] = cur.kinds.as_ref()
        {
            Some(*req_kind)
        } else {
            None
        };
        stack.extend(
            cur.edges
                .iter()
                .rev()
                .filter(|edge| classify::pos_seal(edge.seal) == Flag::Raised)
                .map(|edge| {
                    let next_adj =
                        if matches!(edge.navigation, Navigation::Prior | Navigation::Prev) {
                            cur_single_tok
                        } else {
                            None
                        };
                    (&edge.target, next_adj)
                }),
        );
    }
    if visitor.out.node_mask_any == Flag::Raised && !visitor.out.nodes.is_empty() {
        let single_mask = visitor.out.node_mask;
        visitor
            .out
            .nodes
            .retain(|group| group.iter().all(|&kind| single_mask[kind] == Flag::Lowered));
    }
}

/// Computes whether an `Exclude`/`ExcludeSpan` extent lies strictly inside the root subtree.
pub(super) fn compute_exclude_in_root(
    extent: MatchExtent,
    root: &CompiledShape,
    conditions: &[CompiledCondition],
    or_groups: &[CompiledOrGroup],
) -> Flag {
    match extent {
        MatchExtent::Exclude(slot) => {
            if slot_in_root_subtree(root, Count(0), conditions, or_groups) == Flag::Raised
                && (slot == Count(0)
                    || slot_in_root_subtree(root, slot, conditions, or_groups) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchExtent::ExcludeSpan(slot) => {
            if slot_in_root_subtree(root, Count(0), conditions, or_groups) == Flag::Raised
                && slot_in_root_subtree(root, slot, conditions, or_groups) == Flag::Raised
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Line
        | MatchExtent::Span(_)
        | MatchExtent::Keyed(_)
        | MatchExtent::Bounds(..) => Flag::Lowered,
    }
}

/// Returns [`Flag::Raised`] if `cond` requires owner/parent syntax context during evaluation.
fn cond_uses_owner_context(cond: &CompiledCondition) -> Flag {
    if !cond.reads.is_empty()
        || value_uses_owner_context(&cond.condition.left) == Flag::Raised
        || value_uses_owner_context(&cond.condition.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Indexes `(owner, sibling)` pairs proven by `conds` to satisfy `sibling.start > owner.start`.
fn collect_ordered_slot_pairs(
    conds: &[CompiledCondition],
) -> FxHashMap<(Count, Count), KeyOrderGuard> {
    let mut pairs = FxHashMap::default();
    for cond in conds {
        match (
            &cond.condition.left,
            cond.condition.comparison,
            &cond.condition.right,
        ) {
            (
                MatchValue::Read(owner, MatchProperty::Start),
                Comparison::Less,
                MatchValue::Read(sibling, MatchProperty::Start),
            )
            | (
                MatchValue::Read(sibling, MatchProperty::Start),
                Comparison::Greater,
                MatchValue::Read(owner, MatchProperty::Start),
            )
            | (
                MatchValue::Read(owner, MatchProperty::End),
                Comparison::AtMost | Comparison::Less,
                MatchValue::Read(sibling, MatchProperty::Start),
            )
            | (
                MatchValue::Read(sibling, MatchProperty::Start),
                Comparison::AtLeast | Comparison::Greater,
                MatchValue::Read(owner, MatchProperty::End),
            ) => {
                pairs.extend([((*owner, *sibling), KeyOrderGuard::AfterOwnerStart)]);
            }
            _ => {}
        }
    }
    pairs
}

/// Marks keyed child/field edges with `KeyOrderGuard::AfterOwnerStart` when ordered by conditions.
pub(super) fn mark_keyed_order_guards(shape: &mut CompiledShape, conds: &[CompiledCondition]) {
    let ordered_pairs = collect_ordered_slot_pairs(conds);
    if ordered_pairs.is_empty() {
        return;
    }
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        stack.extend(cur.edges.iter_mut().rev().map(|edge| {
            if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                && let EdgeKey::Equal { sibling, owner, .. } = edge.key
                && let Some(&guard) = ordered_pairs.get(&(owner, sibling))
            {
                edge.order_guard = guard;
            }
            &mut edge.target
        }));
    }
}

/// Context flags needed to derive [`TokenRootPresence`] for a compiled clause.
pub(super) struct TokenRootInputs<'a> {
    /// Compiled root shape.
    pub(super) root: &'a CompiledShape,
    /// Grammar node-only kind mask.
    pub(super) node_kinds: KindMask,
    /// Whether the clause requires ancestor tracking.
    pub(super) needs_ancestors: Flag,
    /// Whether the clause reads field-index properties.
    pub(super) uses_index: Flag,
    /// Whether the clause uses window operators.
    pub(super) has_window: Flag,
    /// Whether any `AncestorCount` slots are present.
    pub(super) has_anc_count_slots: Flag,
    /// Compiled suppression policy.
    pub(super) policy: &'a CompiledPolicy,
    /// Remaining node-level conditions.
    pub(super) conditions: &'a [CompiledCondition],
    /// Remaining node-level OR-groups.
    pub(super) or_groups: &'a [CompiledOrGroup],
}

/// Intersects an existing `KindMask` with a slice of allowed kinds.
fn intersect_kind_mask(existing: KindMask, kinds: &[KindBits]) -> KindMask {
    let mut next = KindMask::EMPTY;
    for &kind in kinds {
        if existing[kind] == Flag::Raised {
            next.extend([kind]);
        }
    }
    next
}

/// Optional proper-ancestor kind mask derived from a parent edge's outgoing edges.
enum ProperAncKinds {
    /// No proper-ancestor kind constraint was found.
    Absent,
    /// First positive upward edge's required syntax kinds.
    Found(KindMask),
}

/// Finds the first positive upward kind constraint on a direct parent target's edges.
fn find_proper_anc_kinds(edges: &[CompiledEdge]) -> ProperAncKinds {
    for sub in edges {
        if classify::pos_seal(sub.seal) == Flag::Raised
            && matches!(
                sub.navigation,
                Navigation::Parent | Navigation::Ancestor | Navigation::Nearest
            )
            && !sub.target.kinds.is_empty()
        {
            let mut mask = KindMask::EMPTY;
            mask.extend(sub.target.kinds.iter().copied());
            return ProperAncKinds::Found(mask);
        }
    }
    ProperAncKinds::Absent
}

/// Derives owner and ancestor kind masks for a token-rooted clause.
fn collect_token_root_anc_masks(
    root: &CompiledShape,
) -> (Flag, KindMask, Flag, KindMask, Flag, KindMask) {
    let mut owner_kinds = KindMask::EMPTY;
    let mut has_owner_kinds = Flag::Lowered;
    let mut req_anc_kinds = KindMask::EMPTY;
    let mut has_req_anc = Flag::Lowered;
    let mut req_proper_anc_kinds = KindMask::EMPTY;
    let mut has_req_proper_anc = Flag::Lowered;
    for edge in &root.edges {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || !matches!(edge.through, EdgePath::Direct)
        {
            continue;
        }
        if edge.navigation == Navigation::Parent && !edge.target.kinds.is_empty() {
            if has_owner_kinds == Flag::Lowered {
                owner_kinds.extend(edge.target.kinds.iter().copied());
                has_owner_kinds = Flag::Raised;
            } else {
                owner_kinds = intersect_kind_mask(owner_kinds, &edge.target.kinds);
            }
            if has_req_proper_anc == Flag::Lowered
                && let ProperAncKinds::Found(mask) = find_proper_anc_kinds(&edge.target.edges)
            {
                req_proper_anc_kinds = mask;
                has_req_proper_anc = Flag::Raised;
            }
        } else if matches!(edge.navigation, Navigation::Ancestor | Navigation::Nearest)
            && !edge.target.kinds.is_empty()
            && has_req_anc == Flag::Lowered
        {
            req_anc_kinds.extend(edge.target.kinds.iter().copied());
            has_req_anc = Flag::Raised;
        } else {
            // Other direct positive edges do not constrain ancestor kind masks.
        }
    }
    (
        has_owner_kinds,
        owner_kinds,
        has_req_anc,
        req_anc_kinds,
        has_req_proper_anc,
        req_proper_anc_kinds,
    )
}

/// Sibling-direction scope checked by [`requires_same_kind_token_edge`].
#[derive(Clone, Copy)]
enum SameKindNavScope {
    /// Any prior, previous, or after sibling edge.
    PriorPrevOrAfter,
    /// Only immediately preceding significant sibling edges (`Prior`).
    PriorOnly,
    /// Only immediately preceding lexical/trivia sibling edges (`Prev`).
    PrevOnly,
}

/// Returns [`Flag::Raised`] if a single-kind token root requires a same-kind sibling along `scope`.
fn requires_same_kind_token_edge(root: &CompiledShape, scope: SameKindNavScope) -> Flag {
    if let [req_kind] = root.kinds.as_ref() {
        for edge in &root.edges {
            let nav_matches = match scope {
                SameKindNavScope::PriorPrevOrAfter => matches!(
                    edge.navigation,
                    Navigation::Prior | Navigation::Prev | Navigation::After
                ),
                SameKindNavScope::PriorOnly => edge.navigation == Navigation::Prior,
                SameKindNavScope::PrevOnly => edge.navigation == Navigation::Prev,
            };
            if classify::pos_seal(edge.seal) == Flag::Raised
                && nav_matches
                && edge.target.element == MatchElement::Token
                && edge.target.kinds.as_ref() == [*req_kind]
            {
                return Flag::Raised;
            }
        }
    }
    Flag::Lowered
}

/// Builds token-root dispatch metadata if the clause can match tokens directly at its root.
pub(super) fn build_token_root_presence(inputs: &TokenRootInputs<'_>) -> TokenRootPresence {
    let root = inputs.root;
    if !matches!(root.element, MatchElement::Token | MatchElement::Element)
        || trie_select::is_node_only_target(root, inputs.node_kinds) != Flag::Lowered
    {
        return TokenRootPresence::NodeOnly;
    }
    let has_sib_edge = root.edges.iter().any(|edge| {
        matches!(
            edge.navigation,
            Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        )
    });
    let whole_tokens = if root.uses_index == Flag::Raised
        || (has_sib_edge && gates::root_is_nonempty(root) == Flag::Lowered)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let require_prior_same_kind =
        requires_same_kind_token_edge(root, SameKindNavScope::PriorPrevOrAfter);
    let require_adjacent_same_kind =
        if requires_same_kind_token_edge(root, SameKindNavScope::PrevOnly) == Flag::Raised {
            AdjacentSameKind::Prev
        } else if requires_same_kind_token_edge(root, SameKindNavScope::PriorOnly) == Flag::Raised {
            AdjacentSameKind::Prior
        } else {
            AdjacentSameKind::None
        };
    let flat_scope = if root.element == MatchElement::Token
        && root.edges.is_empty()
        && root.field_index_tests.is_empty()
        && root.fact_tests.is_empty()
        && root.fact_or_tests.is_empty()
        && root.join_tests.is_empty()
        && inputs.needs_ancestors == Flag::Lowered
        && inputs.uses_index == Flag::Lowered
        && inputs.has_window == Flag::Lowered
        && inputs.has_anc_count_slots == Flag::Lowered
        && !matches!(inputs.policy, CompiledPolicy::SuppressAttributes { .. })
        && inputs
            .conditions
            .iter()
            .chain(
                inputs
                    .or_groups
                    .iter()
                    .flat_map(|group| group.0.iter())
                    .flat_map(|branch| branch.iter()),
            )
            .all(|cond| cond_uses_owner_context(cond) == Flag::Lowered)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let (
        has_owner_kinds,
        owner_kinds,
        has_req_anc,
        req_anc_kinds,
        has_req_proper_anc,
        req_proper_anc_kinds,
    ) = collect_token_root_anc_masks(root);
    let mut indexed_matches: Vec<(usize, CompiledRegex)> =
        root.matches.iter().cloned().enumerate().collect();
    indexed_matches.sort_unstable_by_key(|(idx, re)| (regex_cost_rank(re), *idx));
    let sorted_matches: Box<[CompiledRegex]> =
        indexed_matches.into_iter().map(|(_, re)| re).collect();
    TokenRootPresence::Token(TokenRootMeta {
        kinds: root.kinds.clone(),
        whole_tokens,
        flat_scope,
        require_line_head: root.line_head,
        require_prior_same_kind,
        require_adjacent_same_kind,
        has_owner_kinds,
        owner_kinds: Box::new(owner_kinds),
        has_req_anc,
        req_anc_kinds: Box::new(req_anc_kinds),
        has_req_proper_anc,
        req_proper_anc_kinds: Box::new(req_proper_anc_kinds),
        root_matches: sorted_matches,
    })
}
