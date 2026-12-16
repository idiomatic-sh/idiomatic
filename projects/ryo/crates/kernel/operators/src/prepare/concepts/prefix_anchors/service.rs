//! Build canonical [`TreePattern`]s with all valid rarest-kind [`AnchorPlan`]s and emitted register mappings.
use super::interface::PrefixAnchorsServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::schema::NodeBindings;
use crate::prepare::concepts::prefix::schema::RestoredPrefix;
use crate::prepare::concepts::prefix::schema::{
    BuiltPattern, ChainLink, ChainState, PredKey, PrefixCompiler,
};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    AnchorPlan, AnchorWeight, BytePredicate, HopOp, MatcherPlan, NodeCheck, PatternAxisIdx,
    PatternAxisSpec, PatternKindDispatch, PrefixDispatchOffset, PrefixFingerprint, PrefixMatcher,
    PrefixMatcherId, PrefixOutCol, PrefixPatternBytes, PrefixPredicateId, PrefixReg,
    SyntaxPrefixProgram, TreePattern,
};
use crate::prepare::concepts::prefix_fields::interface::PrefixFieldsServicePort;
use crate::prepare::types::{BoundGraph, BoundNode};
use instrumentation::{Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHasher};
use ryo_table::table::types::{CellWord, Count};
use ryo_tree::tree_read::types::{KindBits, Presence};
use std::hash::{Hash as _, Hasher as _};

/// Emitted register list paired with output columns remapped into `0..emit_regs.len()`.
struct EmitMapping {
    /// Sorted unique registers emitted per matched hit tuple.
    emit_regs: Box<[PrefixReg]>,
    /// Output columns whose `Tree(slot, col)` indices directly address `emit_regs`.
    remapped_output: Box<[PrefixOutCol]>,
}

/// Index into a chain's `links` slice during greedy anchor planning.
#[derive(Clone, Copy)]
struct AnchorLinkIdx(usize);

/// Selected next hop for greedy [`build_anchor_plan`] traversal.
struct ChosenHop {
    /// Index in `links` consumed by this hop.
    link_idx: AnchorLinkIdx,
    /// Runtime hop opcode.
    op: HopOp,
    /// Target register bound by this hop.
    target: PrefixReg,
    /// Static branching weight added to the anchor plan.
    weight: AnchorWeight,
}

/// Pick the lowest-branching unused hop from any bound register to an unbound register.
fn pick_next_hop(
    links: &[ChainLink],
    axis_indices: &[Option<PatternAxisIdx>],
    used_links: &[Presence],
    bound: [Presence; MAX_PATTERN_REGS],
) -> Option<ChosenHop> {
    let mut best: Option<ChosenHop> = None;
    for (link_idx, link) in links.iter().enumerate() {
        if used_links.get(link_idx).copied() != Some(Presence::Absent) {
            continue;
        }
        let cand = match link {
            ChainLink::ParentChild { parent, child } => {
                let p_idx = usize::from(parent.0);
                let c_idx = usize::from(child.0);
                if bound.get(c_idx).copied() == Some(Presence::Present)
                    && bound.get(p_idx).copied() == Some(Presence::Absent)
                {
                    Some(ChosenHop {
                        link_idx: AnchorLinkIdx(link_idx),
                        op: HopOp::ToParent {
                            from: *child,
                            target: *parent,
                        },
                        target: *parent,
                        weight: AnchorWeight(1),
                    })
                } else if bound.get(p_idx).copied() == Some(Presence::Present)
                    && bound.get(c_idx).copied() == Some(Presence::Absent)
                {
                    Some(ChosenHop {
                        link_idx: AnchorLinkIdx(link_idx),
                        op: HopOp::ToChild {
                            from: *parent,
                            target: *child,
                        },
                        target: *child,
                        weight: AnchorWeight(4),
                    })
                } else {
                    None
                }
            }
            ChainLink::Axis {
                from,
                related,
                direction,
                ..
            } => {
                let f_idx = usize::from(from.0);
                let r_idx = usize::from(related.0);
                if bound.get(f_idx).copied() == Some(Presence::Present)
                    && bound.get(r_idx).copied() == Some(Presence::Absent)
                    && let Some(axis) = axis_indices.get(link_idx).copied().flatten()
                {
                    let is_functional = matches!(
                        direction,
                        crate::prepare::concepts::prefix::types::AxisPatternDir::Parent
                            | crate::prepare::concepts::prefix::types::AxisPatternDir::NearestAncestor
                            | crate::prepare::concepts::prefix::types::AxisPatternDir::NextSibling
                            | crate::prepare::concepts::prefix::types::AxisPatternDir::PreviousSibling
                    );
                    Some(ChosenHop {
                        link_idx: AnchorLinkIdx(link_idx),
                        op: HopOp::Axis {
                            from: *from,
                            target: *related,
                            axis,
                        },
                        target: *related,
                        weight: AnchorWeight(if is_functional { 2 } else { 8 }),
                    })
                } else {
                    None
                }
            }
        };
        if let Some(next) = cand
            && best
                .as_ref()
                .is_none_or(|prev| next.weight.0 < prev.weight.0)
        {
            best = Some(next);
            if best.as_ref().is_some_and(|item| item.weight.0 == 1) {
                break;
            }
        }
    }
    best
}

/// Build one [`AnchorPlan`] starting at `anchor` using greedy preference for O(1) `ToParent` hops.
fn build_anchor_plan(
    reg_count: Count,
    links: &[ChainLink],
    axis_indices: &[Option<PatternAxisIdx>],
    anchor: PrefixReg,
) -> Option<AnchorPlan> {
    let total_regs = usize::from(reg_count);
    let mut bound = [Presence::Absent; MAX_PATTERN_REGS];
    let anchor_idx = usize::from(anchor.0);
    *bound.get_mut(anchor_idx)? = Presence::Present;
    let mut bound_count = 1_usize;
    let mut used_links = vec![Presence::Absent; links.len()];
    let mut hops: Vec<HopOp> = Vec::with_capacity(links.len());
    let mut branch_weight = 0_u8;
    let mut branching_hops = 0_u8;

    while bound_count < total_regs {
        let next = pick_next_hop(links, axis_indices, &used_links, bound)?;
        if next.weight.0 >= 4 {
            branching_hops = branching_hops.saturating_add(1);
            if total_regs > 4 && branching_hops > 2 {
                return None;
            }
        }
        if let Some(slot) = used_links.get_mut(next.link_idx.0) {
            *slot = Presence::Present;
        }
        if let Some(slot) = bound.get_mut(usize::from(next.target.0)) {
            *slot = Presence::Present;
        }
        bound_count += 1;
        branch_weight = branch_weight.saturating_add(next.weight.0);
        hops.push(next.op);
    }

    // Any remaining unused links connect two already-bound registers; verify them explicitly.
    for (link_idx, link) in links.iter().enumerate() {
        if used_links.get(link_idx).copied() == Some(Presence::Present) {
            continue;
        }
        match link {
            ChainLink::ParentChild { parent, child } => {
                hops.push(HopOp::VerifyParent {
                    child: *child,
                    parent: *parent,
                });
            }
            ChainLink::Axis { .. } => {
                // Closing a cycle with a transitive axis link is not supported; skip this anchor.
                return None;
            }
        }
    }

    Some(AnchorPlan {
        anchor,
        hops: hops.into_boxed_slice(),
        branch_weight: AnchorWeight(branch_weight),
    })
}

/// Compute the minimal sorted emitted register slice and remap `output_cols` into `0..emit_regs.len()`.
fn build_emit_regs(output_cols: &[PrefixOutCol], fallback_anchor: PrefixReg) -> EmitMapping {
    let mut emit_regs: Vec<PrefixReg> = Vec::with_capacity(MAX_PATTERN_REGS);
    for col in output_cols {
        if let PrefixOutCol::Tree(reg, _) | PrefixOutCol::ChildCount(reg, _) = col
            && !emit_regs.contains(reg)
        {
            emit_regs.push(*reg);
        }
    }
    if emit_regs.is_empty() {
        // Constant-only or 0-column output still needs 1 register word per hit to count rows.
        emit_regs.push(fallback_anchor);
    } else {
        emit_regs.sort_unstable();
    }
    let map_reg = |reg: PrefixReg| -> PrefixReg {
        emit_regs
            .iter()
            .position(|entry| *entry == reg)
            .and_then(|idx| match u8::try_from(idx) {
                Ok(raw) => Some(PrefixReg(raw)),
                Err(_) => None,
            })
            .unwrap_or(PrefixReg(0))
    };
    let remapped: Vec<PrefixOutCol> = output_cols
        .iter()
        .map(|col| match *col {
            PrefixOutCol::Tree(reg, phys) => PrefixOutCol::Tree(map_reg(reg), phys),
            PrefixOutCol::ChildCount(reg, idx) => PrefixOutCol::ChildCount(map_reg(reg), idx),
            other @ (PrefixOutCol::Const(..) | PrefixOutCol::ConstText(_)) => other,
        })
        .collect();
    EmitMapping {
        emit_regs: emit_regs.into_boxed_slice(),
        remapped_output: remapped.into_boxed_slice(),
    }
}

/// Deduplicate and sort a slice of `LiteralWord`s into a boxed slice.
fn canonical_words(words: &[LiteralWord]) -> Box<[LiteralWord]> {
    let mut out = words.to_vec();
    out.sort_unstable();
    out.dedup();
    out.into_boxed_slice()
}

/// Plan all valid anchors after registering the node checks.
fn assemble_pattern(chain: &ChainState, nodes: Vec<NodeCheck>) -> Option<BuiltPattern> {
    let mut axes: Vec<PatternAxisSpec> = Vec::new();
    let mut axis_indices: Vec<Option<PatternAxisIdx>> = Vec::with_capacity(chain.links.len());
    for link in &chain.links {
        match link {
            ChainLink::ParentChild { .. } => axis_indices.push(None),
            ChainLink::Axis {
                direction,
                domain,
                exists,
                ..
            } => {
                let Ok(idx) = u8::try_from(axes.len()) else {
                    return None;
                };
                axes.push(PatternAxisSpec {
                    direction: *direction,
                    domain: domain.clone(),
                    exists: *exists,
                });
                axis_indices.push(Some(PatternAxisIdx(idx)));
            }
        }
    }

    let mut anchors: Vec<AnchorPlan> = Vec::new();
    for (reg_idx, node) in nodes.iter().enumerate() {
        if node.required_kinds.is_empty() {
            continue;
        }
        let Ok(raw_reg) = u8::try_from(reg_idx) else {
            continue;
        };
        if let Some(plan) = build_anchor_plan(
            Count::from(nodes.len()),
            &chain.links,
            &axis_indices,
            PrefixReg(raw_reg),
        ) {
            anchors.push(plan);
        }
    }
    let first_anchor = anchors.first()?.anchor;
    let mapped = build_emit_regs(&chain.output_cols, first_anchor);

    let mut upstream_text_kinds = chain.upstream_text_kinds.clone();
    let mut upstream_all_spans = chain.upstream_all_spans;
    for (reg, node) in chain.regs.iter().zip(&nodes) {
        if reg.reads_base_text == Presence::Present {
            if reg.unfiltered_text_source == Presence::Present || node.required_kinds.is_empty() {
                upstream_all_spans = Presence::Present;
            } else {
                upstream_text_kinds.extend_from_slice(&node.required_kinds);
            }
        }
    }
    let pattern = TreePattern {
        nodes: nodes.into_boxed_slice(),
        axes: axes.into_boxed_slice(),
        guards: chain.guards.clone().into_boxed_slice(),
        checks: chain.checks.clone().into_boxed_slice(),
        child_counts: chain.child_counts.clone().into_boxed_slice(),
        anchors: anchors.into_boxed_slice(),
        emit_regs: mapped.emit_regs,
        upstream_text_kinds: canonical_words(&upstream_text_kinds),
        upstream_text_fields: canonical_words(&chain.upstream_text_fields),
        rhs_text_kinds: canonical_words(&chain.rhs_text_kinds),
        rhs_text_fields: canonical_words(&chain.rhs_text_fields),
        upstream_all_spans,
        rhs_all_spans: chain.rhs_all_spans,
    };
    Some(BuiltPattern {
        pattern,
        remapped_output: mapped.remapped_output,
    })
}

/// Append all resolved `KindBits` for `required` into `out`, deduplicated in ascending order.
fn push_resolved_codes(
    required: &[LiteralWord],
    word_to_codes: &FxHashMap<LiteralWord, Vec<KindBits>>,
    out: &mut Vec<KindBits>,
) {
    let mut local: Vec<KindBits> = Vec::new();
    for &word in required {
        if let Some(codes) = word_to_codes.get(&word) {
            local.extend_from_slice(codes);
        }
    }
    local.sort_unstable();
    local.dedup();
    out.extend_from_slice(&local);
}

/// Build [`PatternKindDispatch`] from a pre-computed kind-word-to-codes map.
fn build_pattern_dispatch_from_map(
    matchers: &[PrefixMatcher],
    word_to_codes: &FxHashMap<LiteralWord, Vec<KindBits>>,
) -> PatternKindDispatch {
    let mut matcher_node_base = Vec::with_capacity(matchers.len());
    let mut matcher_text_base = Vec::with_capacity(matchers.len());
    let mut node_offsets: Vec<PrefixDispatchOffset> = Vec::new();
    let mut node_codes: Vec<KindBits> = Vec::new();
    let mut text_offsets: Vec<PrefixDispatchOffset> = Vec::new();
    let mut text_codes: Vec<KindBits> = Vec::new();

    for matcher in matchers {
        let MatcherPlan::TreePattern(pattern) = &matcher.plan else {
            matcher_node_base.push(PrefixDispatchOffset(u32::MAX));
            matcher_text_base.push(PrefixDispatchOffset(u32::MAX));
            continue;
        };
        let node_base = u32::try_from(node_offsets.len()).unwrap_or(u32::MAX);
        let text_base = u32::try_from(text_offsets.len()).unwrap_or(u32::MAX);
        matcher_node_base.push(PrefixDispatchOffset(node_base));
        matcher_text_base.push(PrefixDispatchOffset(text_base));
        for node in &pattern.nodes {
            node_offsets.push(PrefixDispatchOffset(
                u32::try_from(node_codes.len()).unwrap_or(u32::MAX),
            ));
            push_resolved_codes(&node.required_kinds, word_to_codes, &mut node_codes);
        }
        text_offsets.push(PrefixDispatchOffset(
            u32::try_from(text_codes.len()).unwrap_or(u32::MAX),
        ));
        push_resolved_codes(&pattern.upstream_text_kinds, word_to_codes, &mut text_codes);
        text_offsets.push(PrefixDispatchOffset(
            u32::try_from(text_codes.len()).unwrap_or(u32::MAX),
        ));
        push_resolved_codes(&pattern.rhs_text_kinds, word_to_codes, &mut text_codes);
    }
    node_offsets.push(PrefixDispatchOffset(
        u32::try_from(node_codes.len()).unwrap_or(u32::MAX),
    ));
    text_offsets.push(PrefixDispatchOffset(
        u32::try_from(text_codes.len()).unwrap_or(u32::MAX),
    ));
    PatternKindDispatch {
        matcher_node_base: matcher_node_base.into_boxed_slice(),
        matcher_text_base: matcher_text_base.into_boxed_slice(),
        node_offsets: node_offsets.into_boxed_slice(),
        node_codes: node_codes.into_boxed_slice(),
        text_offsets: text_offsets.into_boxed_slice(),
        text_codes: text_codes.into_boxed_slice(),
    }
}

/// Build the flat CSR [`PatternKindDispatch`] resolving every `TreePattern` kind word to `KindBits` once.
pub(crate) fn build_pattern_dispatch(
    matchers: &[PrefixMatcher],
    kind_words: &[CellWord],
) -> PatternKindDispatch {
    if kind_words.is_empty()
        || !matchers
            .iter()
            .any(|matcher| matches!(matcher.plan, MatcherPlan::TreePattern(_)))
    {
        return PatternKindDispatch::default();
    }
    let word_to_codes = map_kind_word_codes(kind_words);
    build_pattern_dispatch_from_map(matchers, &word_to_codes)
}

/// Map each interned [`LiteralWord`] kind word to the grammar codes that carry it.
fn map_literal_word_codes(kind_words: &[LiteralWord]) -> FxHashMap<LiteralWord, Vec<KindBits>> {
    let mut word_to_codes: FxHashMap<LiteralWord, Vec<KindBits>> = FxHashMap::default();
    for (code_idx, &word) in kind_words.iter().enumerate() {
        if let Ok(code) = u16::try_from(code_idx) {
            word_to_codes
                .entry(word)
                .or_default()
                .push(KindBits::from(code));
        }
    }
    word_to_codes
}

/// Map each dictionary kind word in `kind_words` to the grammar codes that carry it.
fn map_kind_word_codes(kind_words: &[CellWord]) -> FxHashMap<LiteralWord, Vec<KindBits>> {
    let mut word_to_codes: FxHashMap<LiteralWord, Vec<KindBits>> = FxHashMap::default();
    for (code_idx, &word) in kind_words.iter().enumerate() {
        if let Ok(code) = u16::try_from(code_idx) {
            word_to_codes
                .entry(LiteralWord(u64::from(word)))
                .or_default()
                .push(KindBits::from(code));
        }
    }
    word_to_codes
}

/// Scatter one single-node matcher into CSR `entries` across all grammar codes for its required kinds.
fn scatter_matcher(
    id: PrefixMatcherId,
    required_kinds: &[LiteralWord],
    word_to_codes: &FxHashMap<LiteralWord, Vec<KindBits>>,
    cursor: &mut [PrefixDispatchOffset],
    entries: &mut [PrefixMatcherId],
) {
    for &word in required_kinds {
        let Some(codes) = word_to_codes.get(&word) else {
            continue;
        };
        for &code in codes {
            let Some(pos) = cursor.get_mut(usize::from(u16::from(code))) else {
                continue;
            };
            let dst = usize::try_from(pos.0).unwrap_or(usize::MAX);
            if let Some(entry) = entries.get_mut(dst) {
                *entry = id;
            }
            pos.0 = pos.0.saturating_add(1);
        }
    }
}

/// Build the flat CSR `(kind_offsets, kind_entries)` from a pre-computed kind-word map.
fn build_kind_dispatch_from_map(
    matchers: &[PrefixMatcher],
    kind_count: Count,
    word_to_codes: &FxHashMap<LiteralWord, Vec<KindBits>>,
    offsets: &mut Vec<PrefixDispatchOffset>,
    entries: &mut Vec<PrefixMatcherId>,
) {
    let raw_count = usize::from(kind_count);
    let mut counts = vec![0_u32; raw_count];
    for matcher in matchers {
        let MatcherPlan::SingleNode { required_kinds, .. } = &matcher.plan else {
            continue;
        };
        for &word in required_kinds {
            if let Some(codes) = word_to_codes.get(&word) {
                for &code in codes {
                    if let Some(slot) = counts.get_mut(usize::from(u16::from(code))) {
                        *slot = slot.saturating_add(1);
                    }
                }
            }
        }
    }
    offsets.resize(raw_count + 1, PrefixDispatchOffset(0));
    let mut total = 0_u32;
    for (idx, count) in counts.iter().enumerate() {
        if let Some(slot) = offsets.get_mut(idx) {
            *slot = PrefixDispatchOffset(total);
        }
        total = total.saturating_add(*count);
    }
    if let Some(last) = offsets.last_mut() {
        *last = PrefixDispatchOffset(total);
    }
    let Ok(total_usize) = usize::try_from(total) else {
        offsets.clear();
        return;
    };
    entries.resize(total_usize, PrefixMatcherId(0));
    let mut cursor = offsets.clone();
    for (matcher_idx, matcher) in matchers.iter().enumerate() {
        let MatcherPlan::SingleNode { required_kinds, .. } = &matcher.plan else {
            continue;
        };
        let Ok(mid) = u32::try_from(matcher_idx) else {
            break;
        };
        scatter_matcher(
            PrefixMatcherId(mid),
            required_kinds,
            word_to_codes,
            &mut cursor,
            entries,
        );
    }
}

/// Build the flat CSR `(kind_offsets, kind_entries)` indexed by `u16 KindBits` for single-node matchers.
pub(crate) fn build_kind_dispatch(
    matchers: &[PrefixMatcher],
    kind_words: &[CellWord],
    offsets: &mut Vec<PrefixDispatchOffset>,
    entries: &mut Vec<PrefixMatcherId>,
) {
    offsets.clear();
    entries.clear();
    if kind_words.is_empty() || matchers.is_empty() {
        return;
    }
    let word_to_codes = map_kind_word_codes(kind_words);
    build_kind_dispatch_from_map(
        matchers,
        Count::from(kind_words.len()),
        &word_to_codes,
        offsets,
        entries,
    );
}

/// Hash the shared texts, matchers, and node topology tail of a prefix fingerprint.
fn hash_fingerprint_tail(
    hasher: &mut FxHasher,
    nodes: &[BoundNode],
    texts: &[PrefixPatternBytes],
    matchers: &[PrefixMatcher],
    node_to_matcher: &[Option<PrefixMatcherId>],
) -> PrefixFingerprint {
    texts.len().hash(hasher);
    for text in texts {
        text.hash(hasher);
    }
    matchers.len().hash(hasher);
    for matcher in matchers {
        matcher.hash(hasher);
    }
    nodes.len().hash(hasher);
    for (node, entry) in nodes.iter().zip(node_to_matcher) {
        entry.map_or(u64::MAX, |id| u64::from(id.0)).hash(hasher);
        node.inputs.len().hash(hasher);
        for &input in &node.inputs {
            u32::from(input).hash(hasher);
        }
    }
    let finished = hasher.finish();
    PrefixFingerprint(if finished == 0 { 1 } else { finished })
}

/// Reconstruct the canonical [`PredKey`] from a restored [`BytePredicate`].
fn byte_predicate_key(predicate: &BytePredicate) -> PredKey {
    match predicate {
        BytePredicate::Eq(bytes) => PredKey::Eq(bytes.clone()),
        BytePredicate::Ne(bytes) => PredKey::Ne(bytes.clone()),
        BytePredicate::InSet(set) => PredKey::InSet(set.clone()),
        BytePredicate::NotInSet(set) => PredKey::NotInSet(set.clone()),
        BytePredicate::StartsWith(bytes) => PredKey::StartsWith(bytes.clone()),
        BytePredicate::EndsWith(bytes) => PredKey::EndsWith(bytes.clone()),
        BytePredicate::Regex(re) => PredKey::Regex(re.as_str().into()),
        BytePredicate::Glob(glob) => PredKey::Glob(
            glob.compiled
                .patterns()
                .iter()
                .map(|pat| pat.as_str().into())
                .collect(),
            glob.interpreted
                .iter()
                .map(|entry| entry.pattern.0.clone())
                .collect(),
        ),
    }
}

/// Compute a deterministic 64-bit fingerprint over predicates, full matchers, bindings, and graph topology.
fn compute_fingerprint(
    graph: &BoundGraph,
    pred_keys: &FxHashMap<PredKey, PrefixPredicateId>,
    texts: &[PrefixPatternBytes],
    matchers: &[PrefixMatcher],
    node_to_matcher: &[Option<PrefixMatcherId>],
) -> PrefixFingerprint {
    let mut hasher = FxHasher::default();
    pred_keys.len().hash(&mut hasher);
    let mut ordered_preds: Vec<(u32, &PredKey)> =
        pred_keys.iter().map(|(key, id)| (id.0, key)).collect();
    ordered_preds.sort_unstable_by_key(|&(id, _)| id);
    for (id, key) in ordered_preds {
        id.hash(&mut hasher);
        key.hash(&mut hasher);
    }
    hash_fingerprint_tail(&mut hasher, &graph.nodes, texts, matchers, node_to_matcher)
}

/// Deterministically recompute the exact 64-bit prefix fingerprint from restored parts so
/// deserialization never trusts a persisted fingerprint value.
fn compute_fingerprint_from_parts(
    nodes: &[BoundNode],
    predicates: &[BytePredicate],
    texts: &[PrefixPatternBytes],
    matchers: &[PrefixMatcher],
    node_to_matcher: &[Option<PrefixMatcherId>],
) -> PrefixFingerprint {
    if matchers.is_empty() {
        return PrefixFingerprint(0);
    }
    let mut hasher = FxHasher::default();
    predicates.len().hash(&mut hasher);
    for (idx, pred) in predicates.iter().enumerate() {
        let id = u32::try_from(idx).unwrap_or(u32::MAX);
        id.hash(&mut hasher);
        byte_predicate_key(pred).hash(&mut hasher);
    }
    hash_fingerprint_tail(&mut hasher, nodes, texts, matchers, node_to_matcher)
}

/// Rebuild both indexes from the same grammar map. A snapshot never supplies
/// trusted derived state, even when its matcher set is empty.
impl From<RestoredPrefix<'_>> for SyntaxPrefixProgram {
    fn from(restored: RestoredPrefix<'_>) -> Self {
        let RestoredPrefix {
            nodes,
            kind_words,
            predicates,
            texts,
            matchers,
            bindings,
        } = restored;
        let mut offsets = Vec::new();
        let mut entries = Vec::new();
        let mut pattern_dispatch = PatternKindDispatch::default();
        if !kind_words.is_empty() && !matchers.is_empty() {
            let codes = map_literal_word_codes(&kind_words);
            build_kind_dispatch_from_map(
                &matchers,
                Count::from(kind_words.len()),
                &codes,
                &mut offsets,
                &mut entries,
            );
            if matchers
                .iter()
                .any(|matcher| matches!(matcher.plan, MatcherPlan::TreePattern(_)))
            {
                pattern_dispatch = build_pattern_dispatch_from_map(&matchers, &codes);
            }
        }
        let fingerprint = compute_fingerprint_from_parts(
            nodes,
            &predicates,
            &texts,
            &matchers,
            &bindings.node_to_matcher,
        );
        Self {
            fingerprint,
            kind_words_snapshot: kind_words,
            kind_offsets: offsets.into_boxed_slice(),
            kind_entries: entries.into_boxed_slice(),
            pattern_dispatch,
            predicates,
            texts,
            matchers,
            node_to_binding: bindings.node_to_binding.into_boxed_slice(),
            node_to_matcher: bindings.node_to_matcher.into_boxed_slice(),
        }
    }
}
/// Selected syntax anchors for prefix compilation.
#[derive(Clone)]
pub(super) struct PrefixAnchorsService<I, F> {
    /// Record prefix decisions.
    instruments: I,
    /// Bind the field constraints for every register.
    fields: F,
}
impl<I: Instruments, F: PrefixFieldsServicePort> PrefixAnchorsService<I, F> {
    /// Install the caller's selection.
    pub(super) const fn new(instruments: I, fields: F) -> Self {
        Self {
            instruments,
            fields,
        }
    }
}
impl<I: Instruments, F: PrefixFieldsServicePort> PrefixAnchorsServicePort
    for PrefixAnchorsService<I, F>
{
    fn build_tree_pattern(&self, chain: &ChainState) -> Lowering<BuiltPattern> {
        let result = (|| {
            if chain.regs.is_empty() || chain.regs.len() > MAX_PATTERN_REGS {
                return None;
            }
            let _rel = chain.elements_rel?;
            assemble_pattern(chain, Option::from(self.fields.bind_nodes(&chain.regs))?)
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    fn finalize_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        compiler: PrefixCompiler,
        NodeBindings {
            node_to_binding,
            node_to_matcher,
        }: NodeBindings,
    ) -> SyntaxPrefixProgram {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::finalize_program)).into();
        let start = kit.enter(point);
        let mut kind_offsets = Vec::new();
        let mut kind_entries = Vec::new();
        let (kind_words_snapshot, pattern_dispatch) = if kind_words.is_empty() {
            (
                Box::<[LiteralWord]>::default(),
                PatternKindDispatch::default(),
            )
        } else {
            build_kind_dispatch(
                &compiler.matchers,
                kind_words,
                &mut kind_offsets,
                &mut kind_entries,
            );
            let pat_disp = build_pattern_dispatch(&compiler.matchers, kind_words);
            (
                kind_words
                    .iter()
                    .map(|word| LiteralWord(u64::from(*word)))
                    .collect(),
                pat_disp,
            )
        };
        let fingerprint = compute_fingerprint(
            graph,
            &compiler.pred_index,
            &compiler.texts,
            &compiler.matchers,
            &node_to_matcher,
        );
        let program = SyntaxPrefixProgram {
            fingerprint,
            kind_words_snapshot,
            kind_offsets: kind_offsets.into_boxed_slice(),
            kind_entries: kind_entries.into_boxed_slice(),
            pattern_dispatch,
            predicates: compiler.predicates.into_boxed_slice(),
            texts: compiler.texts.into_boxed_slice(),
            matchers: compiler.matchers.into_boxed_slice(),
            node_to_binding: node_to_binding.into_boxed_slice(),
            node_to_matcher: node_to_matcher.into_boxed_slice(),
        };
        kit.leave(
            start,
            &[
                MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(kind_words.len()).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT.into(),
                    value: u64::try_from(program.kind_entries.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
        program
    }
}
