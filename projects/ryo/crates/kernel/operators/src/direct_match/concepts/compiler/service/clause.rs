//! Single-clause lowering, predicate pushdown, and root metadata derivation.

/// Clause metadata derivation helpers (required kinds, order guards, token-root metadata).
mod meta;

use self::meta::{
    RequiredKindCollector, TokenRootInputs, build_token_root_presence, collect_key_only_slots,
    collect_required_kinds, compute_exclude_in_root, mark_keyed_order_guards,
};
use super::super::types::local::OrGroupSplit;
use super::super::types::{
    CompilerStr, DraftClause, PackState, RootFactSpanCmp, ShapeCtx, SlotCapabilityDomain,
};
use super::{
    classify, conditions, edge_order, gates, join_pushdown, pushdown, pushdown_facts, screening,
    screening_policy, shape, shape_validate, trie_select,
};
use crate::direct_match::concepts::vm_ir::ops::VmProgram;
use crate::direct_match::concepts::vm_ir::schema::{CapturePattern, SlotTarget};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, CompiledEdge, CompiledShape, FactRead, MaxByteOffset, ScreenId,
};
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledOrGroup, DescendBits, RequiredAdjacentToken,
    RuleOrdinal,
};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchClause, MatchProperty, MatchValue, Navigation,
    StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::PropertySupport;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Pre-scanned clause flags derived from all conditions, OR-groups, and structural edges prior to shape lowering.
struct ClausePreScan {
    /// Whether any condition uses window or file-stream operators.
    has_window: Flag,
    /// Whether any condition, join test, or structural edge key reads `MatchProperty::FieldIndex`.
    uses_index: Flag,
    /// Deduplicated `(slot, kinds)` queries referenced by `MatchValue::AncestorCount`.
    anc_count_queries: Vec<crate::direct_match::schema::internal::AncCountQuery>,
}

/// Returns [`Flag::Raised`] if any test in `tests` reads `MatchProperty::FieldIndex`.
fn tests_use_field_index(tests: &[StructuralTest]) -> Flag {
    for test in tests {
        if let StructuralTest::Join {
            other_prop,
            self_prop,
            ..
        } = test
            && (*other_prop == MatchProperty::FieldIndex || *self_prop == MatchProperty::FieldIndex)
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Pushes child targets onto `stack`, returning [`Flag::Raised`] if any edge key uses `FieldIndex`.
fn push_edges_checking_field_index<'a>(
    edges: &'a [StructuralEdge],
    stack: &mut Vec<&'a StructuralMatch>,
) -> Flag {
    for edge in edges {
        if matches!(
            edge.key,
            EdgeKey::Equal {
                property: MatchProperty::FieldIndex,
                ..
            }
        ) {
            return Flag::Raised;
        }
        stack.push(&edge.target);
    }
    Flag::Lowered
}

/// Scans a `StructuralMatch` tree for any `MatchProperty::FieldIndex` demand
/// on structural join tests or keyed sibling/child edges.
fn shape_uses_field_index(shape: &StructuralMatch) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if tests_use_field_index(&cur.tests) == Flag::Raised {
            return Flag::Raised;
        }
        if push_edges_checking_field_index(&cur.edges, &mut stack) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Scans all conditions, OR-groups, and structural edges in `clause` for window, field-index, and ancestor-count use.
fn scan_clause_flags(clause: &MatchClause) -> ClausePreScan {
    let mut has_window = Flag::Lowered;
    let mut uses_index = shape_uses_field_index(&clause.root);
    let mut anc_count_queries = Vec::new();
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    ) {
        if classify::has_win(&cond.left) == Flag::Raised
            || classify::has_win(&cond.right) == Flag::Raised
        {
            has_window = Flag::Raised;
        }
        if classify::val_uses_field_index(&cond.left) == Flag::Raised
            || classify::val_uses_field_index(&cond.right) == Flag::Raised
        {
            uses_index = Flag::Raised;
        }
        classify::collect_anc_count_queries(&cond.left, &mut anc_count_queries);
        classify::collect_anc_count_queries(&cond.right, &mut anc_count_queries);
    }
    ClausePreScan {
        has_window,
        uses_index,
        anc_count_queries,
    }
}

/// Compiled clause conditions split into file-level guards, node conditions, and collection slots.
struct CompiledClauseConds {
    /// File-only scalar guard conditions.
    file_guards: Vec<CompiledCondition>,
    /// File-only disjunctive OR-groups.
    file_or_groups: Vec<CompiledOrGroup>,
    /// Remaining node-level conditions.
    raw_conditions: Vec<CompiledCondition>,
    /// Remaining node-level OR-groups.
    or_groups: Vec<CompiledOrGroup>,
    /// Capture slots expanded by multi-row collection properties.
    col_slots: BTreeSet<Count>,
    /// Whether any compiled condition or OR-group requires CFG evaluation.
    needs_cfg: Flag,
}

/// Collects the first DFS pre-order capability domain for each capture slot bound in `root`.
fn collect_first_slot_domains(
    root: &StructuralMatch,
    node_kinds: KindMask,
) -> FxHashMap<Count, SlotCapabilityDomain> {
    let mut domains = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        let slot_opt = match cur.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
            CaptureMode::Local => None,
        };
        if let Some(slot) = slot_opt
            && !domains.contains_key(&slot)
        {
            let domain =
                shape_validate::classify_element_domain(cur.element, &cur.kinds, node_kinds);
            domains.extend([(slot, domain)]);
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    domains
}

/// Validate that `property` is supported on the element bound to `slot`.
fn require_slot_property_supported(
    first_domains: &FxHashMap<Count, SlotCapabilityDomain>,
    pack: &PackState,
    slot: Count,
    property: SyntaxProperty,
) -> Result<(), DirectCompileError> {
    if let Some(domain) = first_domains.get(&slot).copied() {
        shape_validate::require_domain_property_supported(pack.capabilities, domain, property)
    } else {
        if pack.capabilities.supported_properties.support(property) == PropertySupport::Unsupported
        {
            return Err(DirectCompileError::UnsupportedProperty(property));
        }
        Ok(())
    }
}

/// Validates fact reads for one condition, updating `col_slots` and returning CFG demand.
fn record_condition_reads(
    first_domains: &FxHashMap<Count, SlotCapabilityDomain>,
    pack: &PackState,
    reads: &[FactRead],
    col_slots: &mut BTreeSet<Count>,
) -> Result<Flag, DirectCompileError> {
    let mut needs_cfg = Flag::Lowered;
    for read in reads {
        require_slot_property_supported(first_domains, pack, read.slot, read.property)?;
        if classify::is_flow(read.property) == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
        if classify::is_col(read.property) == Flag::Raised {
            col_slots.extend([read.slot]);
        }
    }
    Ok(needs_cfg)
}

/// Validates and compiles all scalar conditions and OR-groups in `clause`.
fn compile_clause_conditions(
    clause: &MatchClause,
    pack: &mut PackState,
    node_kinds: KindMask,
    literal_groups: &mut Vec<Box<[ScreenId]>>,
) -> Result<CompiledClauseConds, DirectCompileError> {
    let first_domains = collect_first_slot_domains(&clause.root, node_kinds);
    let mut file_guards = Vec::new();
    let mut raw_conditions = Vec::new();
    let mut col_slots = BTreeSet::new();
    let mut needs_cfg = Flag::Lowered;
    for cond in &clause.conditions {
        conditions::validate_cond_regex(&clause.root, cond)?;
        let compiled = conditions::compile_cond(cond)?;
        if matches!(cond.left, MatchValue::Path(_)) || matches!(cond.right, MatchValue::Path(_)) {
            if pack
                .capabilities
                .supported_properties
                .support(SyntaxProperty::FlowPath)
                == PropertySupport::Unsupported
            {
                return Err(DirectCompileError::UnsupportedProperty(
                    SyntaxProperty::FlowPath,
                ));
            }
            needs_cfg = Flag::Raised;
        }
        if record_condition_reads(&first_domains, pack, &compiled.reads, &mut col_slots)?
            == Flag::Raised
        {
            needs_cfg = Flag::Raised;
        }
        if classify::is_file_only(cond) == Flag::Raised {
            file_guards.push(compiled);
        } else {
            if cond.comparison == Comparison::Matches
                && matches!(
                    cond.left,
                    MatchValue::Read(_, MatchProperty::Text | MatchProperty::Op)
                )
                && let MatchValue::Bytes(pat) = &cond.right
            {
                screening_policy::screen_pos_regex(
                    CompilerStr(pat.as_ref()),
                    &mut pack.needles,
                    literal_groups,
                );
            }
            raw_conditions.push(compiled);
        }
    }
    let conditions::CompiledOrGroups {
        split: OrGroupSplit {
            file_or_groups,
            or_groups,
        },
        needs_cfg: or_needs_cfg,
    } = conditions::compile_or_groups(&clause.root, &clause.or_groups)?;
    if or_needs_cfg == Flag::Raised {
        needs_cfg = Flag::Raised;
    }
    for read in file_or_groups
        .iter()
        .chain(&or_groups)
        .flat_map(|group| group.0.iter())
        .flat_map(|branch| branch.iter())
        .flat_map(|compiled| compiled.reads.iter())
    {
        require_slot_property_supported(&first_domains, pack, read.slot, read.property)?;
        if classify::is_col(read.property) == Flag::Raised {
            col_slots.extend([read.slot]);
        }
    }
    Ok(CompiledClauseConds {
        file_guards,
        file_or_groups,
        raw_conditions,
        or_groups,
        col_slots,
        needs_cfg,
    })
}

/// Returns [`Flag::Raised`] if any direct edge in `edges` navigates across siblings.
fn has_sibling_navigation(edges: &[CompiledEdge]) -> Flag {
    if edges.iter().any(|sub_edge| {
        matches!(
            sub_edge.navigation,
            Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        )
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if any root child target is token-based and navigates siblings.
fn root_reuses_tokens(root: &CompiledShape, node_kinds: KindMask) -> Flag {
    for edge in &root.edges {
        if trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
            && has_sibling_navigation(&edge.target.edges) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Mutable pushdown inputs bundled to keep helper arity compact.
struct ClausePushdownState<'a> {
    /// Compiled root shape mutated by pushdowns.
    root: &'a mut CompiledShape,
    /// Remaining node-level OR-groups.
    or_groups: &'a mut Vec<CompiledOrGroup>,
    /// Capture slots expanded by collection properties.
    col_slots: &'a BTreeSet<Count>,
    /// Whether the clause uses window operators.
    has_window: Flag,
    /// Pack-wide interning tables.
    pack: &'a mut PackState,
    /// Literal screening groups collected for the clause.
    literal_groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Regex screening IDs collected for the clause.
    regex_ids: &'a mut Vec<ScreenId>,
}

/// Returns the root capture slot if its span coordinates are invariant across evaluation
/// (neither expanded/rebound by a collection property nor narrowed by a regex capture group).
fn stable_root_slot(root: &CompiledShape, col_slots: &BTreeSet<Count>) -> SlotTarget {
    if !matches!(root.capture_pattern, CapturePattern::Whole) {
        return SlotTarget::Absent;
    }
    let slot = match root.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot_idx) | CaptureMode::KeyOnly(slot_idx) => slot_idx,
        CaptureMode::Local => return SlotTarget::Absent,
    };
    if col_slots.contains(&slot) {
        SlotTarget::Absent
    } else {
        SlotTarget::Slot(slot)
    }
}

/// Returns [`Flag::Raised`] if any read in `reads` touches a collection-expanded slot.
fn reads_expand_slot(reads: &[FactRead], col_slots: &BTreeSet<Count>) -> Flag {
    if reads.iter().any(|read| col_slots.contains(&read.slot)) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Runs all predicate, OR-group, join, and edge-ordering pushdowns on `root`.
fn run_clause_pushdowns(
    raw_conditions: Vec<CompiledCondition>,
    state: &mut ClausePushdownState<'_>,
) -> (Vec<CompiledCondition>, RootFactSpanCmp) {
    let mut cond_list = Vec::with_capacity(raw_conditions.len());
    for cond in raw_conditions {
        let expands_slot = reads_expand_slot(&cond.reads, state.col_slots) == Flag::Raised;
        if pushdown_facts::try_push_fact_test(state.root, &cond) == Flag::Raised && !expands_slot {
            continue;
        }
        cond_list.push(cond);
    }
    pushdown::push_text_op_tests(state.root, &mut cond_list, state.col_slots);
    pushdown_facts::push_or_group_necessary_unions(state.root, state.or_groups, state.col_slots);
    screening::screen_pushed_shape(
        state.root,
        state.pack.capabilities,
        &mut state.pack.needles,
        state.literal_groups,
        &mut state.pack.regexes,
        state.regex_ids,
    );
    pushdown_facts::push_single_slot_or_groups(state.root, state.or_groups, state.col_slots);
    if state.has_window == Flag::Raised {
        edge_order::hoist_cheap_structural_guards_with_window(state.root);
    } else {
        edge_order::hoist_cheap_structural_guards_without_window(state.root);
    }
    let root_fact_cmp_span = match stable_root_slot(state.root, state.col_slots) {
        SlotTarget::Absent => RootFactSpanCmp::Absent,
        SlotTarget::Slot(_) => gates::extract_root_fact_cmp_span(state.root, &cond_list),
    };
    join_pushdown::push_join_tests(state.root, &mut cond_list, state.col_slots);
    mark_keyed_order_guards(state.root, &cond_list);
    if state.has_window == Flag::Raised {
        edge_order::hoist_cheap_structural_guards_with_window(state.root);
    } else {
        edge_order::hoist_cheap_structural_guards_without_window(state.root);
    }
    edge_order::mark_row_independent_edges(state.root);
    let mut indexed_conds: Vec<(usize, CompiledCondition)> =
        cond_list.into_iter().enumerate().collect();
    indexed_conds
        .sort_unstable_by_key(|(idx, cond)| (conditions::cond_stage(cond, state.col_slots), *idx));
    let sorted_conds: Vec<CompiledCondition> =
        indexed_conds.into_iter().map(|(_, cond)| cond).collect();
    (sorted_conds, root_fact_cmp_span)
}

/// Finalizes derived metadata and constructs the [`DraftClause`] output.
struct DraftAssembly {
    /// Owning rule ordinal.
    rule: RuleOrdinal,
    /// Clause ordinal within the owning rule.
    clause_in_rule: Count,
    /// Pre-scanned clause flags and ancestor-count slots.
    pre: ClausePreScan,
    /// Lowered and pushdown-optimized root shape.
    root: CompiledShape,
    /// File-only guard conditions.
    file_guards: Vec<CompiledCondition>,
    /// File-only disjunctive OR-groups.
    file_or_groups: Vec<CompiledOrGroup>,
    /// Remaining node-level conditions.
    cond_list: Vec<CompiledCondition>,
    /// Remaining node-level OR-groups.
    or_groups: Vec<CompiledOrGroup>,
    /// Collection-expanded capture slots.
    col_slots: BTreeSet<Count>,
    /// Collected literal screening groups.
    literal_groups: Vec<Box<[ScreenId]>>,
    /// Collected regex screening identifiers.
    regex_ids: Vec<ScreenId>,
    /// Whether the clause requires token materialization.
    needs_tokens: Flag,
    /// Whether the clause requires CFG construction.
    needs_cfg: Flag,
    /// Whether the clause requires ancestor capture for ancestor counts.
    needs_anc_capture: Flag,
    /// Extracted root fact-vs-span comparison.
    root_fact_cmp_span: RootFactSpanCmp,
}

/// Assembles the final `DraftClause` from lowered shapes, conditions, and screening metadata.
fn assemble_draft_clause(
    clause: &MatchClause,
    pack: &mut PackState,
    node_kinds: KindMask,
    asm: DraftAssembly,
) -> Result<DraftClause, DirectCompileError> {
    let mut root = asm.root;
    let policy = screening_policy::compile_policy(&clause.suppression, pack)?;
    let max_root_end = match stable_root_slot(&root, &asm.col_slots) {
        SlotTarget::Absent => MaxByteOffset::Unbounded,
        SlotTarget::Slot(_) => gates::extract_max_end(&root, &asm.cond_list),
    };
    let derived = gates::derive_needles_and_flags(&mut root, node_kinds, pack.capabilities);
    let reuses_root_tokens = root_reuses_tokens(&root, node_kinds);
    let needs_ancestors = if asm.pre.uses_index == Flag::Raised
        || asm.needs_anc_capture == Flag::Raised
        || classify::shape_needs_ancestors(&root) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let token_root = build_token_root_presence(&TokenRootInputs {
        root: &root,
        node_kinds,
        needs_ancestors,
        uses_index: asm.pre.uses_index,
        has_window: asm.pre.has_window,
        has_anc_count_slots: asm.needs_anc_capture,
        policy: &policy,
        conditions: &asm.cond_list,
        or_groups: &asm.or_groups,
    });
    let exclude_in_root =
        compute_exclude_in_root(clause.extent, &root, &asm.cond_list, &asm.or_groups);
    let mut req_kinds = RequiredKindCollector {
        node_mask: KindMask::EMPTY,
        node_mask_any: Flag::Lowered,
        token_mask: KindMask::EMPTY,
        token_mask_any: Flag::Lowered,
        nodes: Vec::new(),
        tokens: Vec::new(),
        adj_tok: RequiredAdjacentToken::Any,
    };
    collect_required_kinds(&root, &root.kinds, node_kinds, &mut req_kinds);

    Ok(DraftClause {
        clause: CompiledClause {
            rule: asm.rule,
            clause_in_rule: asm.clause_in_rule,
            vm: VmProgram::empty(),
            root_needles: Box::new([]),
            token_root,
            line_spatial: clause.root.line_spatial.clone(),
            spatial_ref: ClauseSpatialRef::None,
            anc_count_queries: asm.pre.anc_count_queries.into_boxed_slice(),
            extent: clause.extent,
            file_guards: asm.file_guards.into_boxed_slice(),
            file_or_groups: asm.file_or_groups.into_boxed_slice(),
            conditions: asm.cond_list.into_boxed_slice(),
            or_groups: asm.or_groups.into_boxed_slice(),
            policy,
            literal_groups: asm.literal_groups.into_boxed_slice(),
            regex_ids: asm.regex_ids.into_boxed_slice(),
            needs_tokens: asm.needs_tokens,
            needs_cfg: asm.needs_cfg,
            has_window: asm.pre.has_window,
            uses_index: asm.pre.uses_index,
            first_byte: derived.first_byte.0,
            root_needs_tokens: derived.root_needs_tokens,
            reuses_root_tokens,
            needs_ancestors,
            exclude_in_root,
            req_node_mask: req_kinds.node_mask,
            req_node_mask_any: req_kinds.node_mask_any,
            req_token_mask: req_kinds.token_mask,
            req_token_mask_any: req_kinds.token_mask_any,
            required_node_kinds: req_kinds.nodes.into_boxed_slice(),
            required_token_kinds: req_kinds.tokens.into_boxed_slice(),
            required_adj_token_kind: req_kinds.adj_tok,
            descend_bits: DescendBits::empty(),
            descend_unknown: Flag::Lowered,
        },
        root,
        max_end: max_root_end,
        root_fact_cmp_span: asm.root_fact_cmp_span,
    })
}

/// Lowers a single `MatchClause` into a `DraftClause` with pushed predicates and metadata.
pub(super) fn compile_clause(
    rule: RuleOrdinal,
    clause_in_rule: Count,
    clause: &MatchClause,
    pack: &mut PackState,
    node_kinds: KindMask,
    max_kind: &mut Count,
) -> Result<DraftClause, DirectCompileError> {
    let pre = scan_clause_flags(clause);
    let needs_anc_capture = if pre.anc_count_queries.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut slot_domains = BTreeMap::new();
    shape_validate::collect_slot_domains(&clause.root, node_kinds, &mut slot_domains);
    let key_only_slots = collect_key_only_slots(clause);
    let mut ctx = ShapeCtx {
        pack,
        node_kinds,
        slot_domains,
        max_kind: *max_kind,
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        literal_groups: Vec::new(),
        regex_ids: Vec::new(),
        uses_index: pre.uses_index,
        has_window: pre.has_window,
        needs_anc_capture,
        key_only_slots,
    };
    let mut root = shape::compile_root_shape(&clause.root, &mut ctx)?;
    *max_kind = ctx.max_kind;
    let ShapeCtx {
        needs_tokens,
        mut needs_cfg,
        mut literal_groups,
        mut regex_ids,
        key_only_slots: validated_key_only,
        ..
    } = ctx;
    let mut seen = BTreeSet::new();
    shape_validate::validate_shape(
        &root,
        &mut seen,
        pack.capabilities.multi_valued_fields,
        &validated_key_only,
    )?;

    let CompiledClauseConds {
        file_guards,
        file_or_groups,
        raw_conditions,
        mut or_groups,
        col_slots,
        needs_cfg: cond_needs_cfg,
    } = compile_clause_conditions(clause, pack, node_kinds, &mut literal_groups)?;
    if cond_needs_cfg == Flag::Raised {
        needs_cfg = Flag::Raised;
    }

    let (cond_list, root_fact_cmp_span) = run_clause_pushdowns(
        raw_conditions,
        &mut ClausePushdownState {
            root: &mut root,
            or_groups: &mut or_groups,
            col_slots: &col_slots,
            has_window: pre.has_window,
            pack,
            literal_groups: &mut literal_groups,
            regex_ids: &mut regex_ids,
        },
    );
    assemble_draft_clause(
        clause,
        pack,
        node_kinds,
        DraftAssembly {
            rule,
            clause_in_rule,
            pre,
            root,
            file_guards,
            file_or_groups,
            cond_list,
            or_groups,
            col_slots,
            literal_groups,
            regex_ids,
            needs_tokens,
            needs_cfg,
            needs_anc_capture,
            root_fact_cmp_span,
        },
    )
}
