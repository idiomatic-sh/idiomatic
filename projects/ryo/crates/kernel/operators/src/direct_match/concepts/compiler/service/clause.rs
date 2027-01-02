//! Single-clause lowering, predicate pushdown, and root metadata derivation.

use super::super::schema::{
    ClauseSlots, CompiledClauseConds, CompiledDraftOut, PushdownOut, SlotReads, TokenRootInputs,
};
use super::super::types::{
    ClauseCompileEnv, ClauseConditionCompiler, ClausePreScan, ClausePushdownState, DraftAssembly,
    DraftClause, RequiredKindCollector, ShapeCtx,
};
use super::{
    classify, clause_meta, clause_semantic, conditions, edge_order, gates, ir_builders,
    join_pushdown, pushdown, pushdown_facts, scoped_guards, screening, screening_policy, shape,
    shape_validate, trie_select,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    HoistedShape, LiteralScreenBuf, ShapeScreenBuf,
};
use crate::direct_match::concepts::compiler_shape::schema::{CompiledOrGroups, OrGroupSplit};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerStr, RootFactSpanCmp, SlotCapabilityDomain,
};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, BorrowedTextFact, ClauseSpatialRef, CompiledEdge, CompiledPolicy, CompiledShape,
    FactRead, MaxByteOffset, RowStrategy,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, DESCEND_BITS_EMPTY, RequiredAdjacentToken, SlotTarget,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledOrGroup, RuleOrdinal,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, EMPTY_KIND_MASK};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchClause, MatchExtent, MatchProperty, MatchValue,
    Navigation, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::PropertySupport;
use ryo_relations::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::mem;

/// Derive the row operator from the conditions remaining after pushdown.
/// Window state is scoped to either an entire file or one group of anchors.
fn row_strategy(
    pre: &ClausePreScan,
    extent: MatchExtent,
    policy: &CompiledPolicy,
    conditions: &[CompiledCondition],
    groups: &[CompiledOrGroup],
) -> RowStrategy {
    if pre.has_window == Flag::Raised {
        // The first-by-key reduction is exact only for the whole condition.
        // Slot zero alone must suffice to project and govern the finding.
        if extent == MatchExtent::Single
            && !matches!(policy, CompiledPolicy::SuppressAttributes { .. })
            && groups.is_empty()
            && let [predicate] = conditions
            && let MatchValue::PriorCountInFile(inner) = &predicate.condition.left
            && matches!(inner.as_ref(), MatchValue::Read(_, MatchProperty::Fact(_)))
            && predicate.condition.comparison == Comparison::Greater
            && let MatchValue::Number(zero) = &predicate.condition.right
            && i64::from(*zero) == 0
            && let [read] = predicate.reads.as_ref()
            // A byte comparison can reject numbers. A partition must count
            // them, including raw-string flags that some providers expose as 0/1.
            && read.property != SyntaxProperty::StringRaw
            && BorrowedTextFact::from(read.property).0 == Flag::Raised
        {
            return RowStrategy::Repeated(*read);
        }

        if conditions
            .iter()
            .chain(groups.iter().flat_map(|group| group.0.iter().flatten()))
            .any(|cond| cond.meta.has_file_stream == Flag::Raised)
        {
            return RowStrategy::File;
        }
        return RowStrategy::Group;
    }
    if conditions
        .iter()
        .any(|cond| matches!(cond.condition.right, MatchValue::Path(_)))
        || conditions
            .iter()
            .flat_map(|cond| cond.reads.iter())
            .any(|read| classify::is_col(read.property) == Flag::Raised)
    {
        return RowStrategy::Expand;
    }
    RowStrategy::Scalar
}

/// Collect all positional consumers while checking which sibling keys
/// are referenced elsewhere. One indexed slot must not widen unrelated lists.
fn collect_clause_slots(clause: &MatchClause) -> ClauseSlots {
    let SlotReads {
        mut external,
        mut indexed,
    } = clause_meta::collect_extent_and_cond_slots(clause);
    let mut key_only = FxHashSet::with_hasher(FxBuildHasher);
    let mut uses_index = Flag::Lowered;
    let mut stack = vec![&clause.root];
    while let Some(shape) = stack.pop() {
        shape.tests.iter().for_each(|test| {
            if let StructuralTest::Join {
                other_slot,
                other_prop,
                self_prop,
                ..
            } = test
            {
                external.extend([*other_slot]);
                if *self_prop == MatchProperty::FieldIndex {
                    uses_index = Flag::Raised;
                }
                if *other_prop == MatchProperty::FieldIndex {
                    indexed.extend([*other_slot]);
                }
            }
        });
        shape.edges.iter().for_each(|edge| {
            if let EdgeKey::Equal {
                owner,
                sibling,
                property,
            } = edge.key
            {
                key_only.extend([sibling]);
                external.extend([owner]);
                if property == MatchProperty::FieldIndex {
                    indexed.extend([owner, sibling]);
                }
            }
            stack.push(&edge.target);
        });
    }
    let key_only = &key_only - &external;
    if !indexed.is_empty() {
        uses_index = Flag::Raised;
    }
    ClauseSlots {
        key_only,
        indexed,
        uses_index,
    }
}

/// Scans all conditions and OR-groups in `clause` for window, field-index, and ancestor-count use.
fn scan_clause_flags(clause: &MatchClause, slots: &ClauseSlots) -> ClausePreScan {
    let mut has_window = Flag::Lowered;
    let mut anc_count_queries: Vec<AncCountQuery> = Vec::new();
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
        classify::collect_anc_count_queries(&cond.left, &mut anc_count_queries);
        classify::collect_anc_count_queries(&cond.right, &mut anc_count_queries);
    }
    let mut indexed_slots: Vec<Count> = slots.indexed.iter().copied().collect();
    indexed_slots.sort_unstable();
    ClausePreScan {
        indexed_slots: indexed_slots.into_boxed_slice(),
        has_window,
        uses_index: slots.uses_index,
        anc_count_queries,
    }
}

/// Collects the first DFS pre-order capability domain for each capture slot bound in `root`.
fn collect_first_slot_domains(
    root: &StructuralMatch,
    node_kinds: KindMask,
) -> FxHashMap<Count, SlotCapabilityDomain> {
    let mut domains = FxHashMap::with_hasher(FxBuildHasher);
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

impl ClauseConditionCompiler<'_> {
    /// Validates fact reads for one condition, updating `self.col_slots` and `self.needs_cfg`.
    fn record_reads(&mut self, reads: &[FactRead]) -> Result<(), DirectCompileError> {
        for read in reads {
            if let Some(domain) = self.first_domains.get(&read.slot).copied() {
                shape_validate::require_domain_property_supported(
                    self.pack.capabilities,
                    domain,
                    read.property,
                )?;
            } else if self.pack.capabilities.supported_properties[read.property]
                == PropertySupport::Unsupported
            {
                return Err(DirectCompileError::UnsupportedProperty(read.property));
            } else {
                // Supported property on unbound/implicit slot.
            }
            if classify::is_flow(read.property) == Flag::Raised {
                self.needs_cfg = Flag::Raised;
            }
            if classify::is_col(read.property) == Flag::Raised {
                self.col_slots.extend([read.slot]);
            }
        }
        Ok(())
    }

    /// Validates and compiles all scalar conditions and OR-groups in `clause`.
    fn compile(mut self, clause: &MatchClause) -> Result<CompiledClauseConds, DirectCompileError> {
        let mut file_guards = Vec::with_capacity(clause.conditions.len());
        let mut raw_conditions = Vec::with_capacity(clause.conditions.len());
        for cond in &clause.conditions {
            conditions::validate_cond_regex(&clause.root, cond)?;
            let compiled = conditions::compile_cond(cond, self.regex_cache)?;
            if matches!(cond.left, MatchValue::Path(_)) || matches!(cond.right, MatchValue::Path(_))
            {
                if self.pack.capabilities.supported_properties[SyntaxProperty::FlowPath]
                    == PropertySupport::Unsupported
                {
                    return Err(DirectCompileError::UnsupportedProperty(
                        SyntaxProperty::FlowPath,
                    ));
                }
                self.needs_cfg = Flag::Raised;
            }
            self.record_reads(&compiled.reads)?;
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
                    let mut lit_buf = LiteralScreenBuf {
                        needles: &mut self.pack.needles,
                        groups: self.literal_groups,
                    };
                    screening_policy::screen_pos_regex(CompilerStr(pat.as_ref()), &mut lit_buf);
                }
                raw_conditions.push(compiled);
            }
        }
        let CompiledOrGroups {
            split:
                OrGroupSplit {
                    file_or_groups,
                    or_groups,
                },
            needs_cfg: or_needs_cfg,
        } = conditions::compile_or_groups(&clause.root, &clause.or_groups, self.regex_cache)?;
        if or_needs_cfg == Flag::Raised {
            self.needs_cfg = Flag::Raised;
        }
        for read in file_or_groups
            .iter()
            .chain(&or_groups)
            .flat_map(|group| group.0.iter())
            .flat_map(|branch| branch.iter())
            .flat_map(|compiled| compiled.reads.iter())
        {
            if let Some(domain) = self.first_domains.get(&read.slot).copied() {
                shape_validate::require_domain_property_supported(
                    self.pack.capabilities,
                    domain,
                    read.property,
                )?;
            } else if self.pack.capabilities.supported_properties[read.property]
                == PropertySupport::Unsupported
            {
                return Err(DirectCompileError::UnsupportedProperty(read.property));
            } else {
                // Supported property on unbound/implicit slot.
            }
            if classify::is_col(read.property) == Flag::Raised {
                self.col_slots.extend([read.slot]);
            }
        }
        Ok(CompiledClauseConds {
            file_guards,
            file_or_groups,
            raw_conditions,
            or_groups,
            col_slots: self.col_slots,
            needs_cfg: self.needs_cfg,
        })
    }
}

/// Returns [`Flag::Raised`] if any direct edge in `edges` navigates across siblings.
fn has_sibling_navigation(edges: &[CompiledEdge]) -> Flag {
    for sub_edge in edges {
        if matches!(
            sub_edge.navigation,
            Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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
    for read in reads {
        if col_slots.contains(&read.slot) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl ClausePushdownState<'_> {
    /// Runs all predicate, OR-group, join, and edge-ordering pushdowns on `self.root`.
    fn run(&mut self, mut cond_list: Vec<CompiledCondition>) -> PushdownOut {
        cond_list.retain(|cond| {
            let expands_slot = reads_expand_slot(&cond.reads, self.col_slots) == Flag::Raised;
            let pushed = pushdown_facts::try_push_fact_test(self.root, cond) == Flag::Raised;
            expands_slot || !pushed
        });
        let cond_list = pushdown::push_text_op_tests(self.root, cond_list, self.col_slots);
        pushdown_facts::push_or_group_necessary_unions(self.root, self.or_groups, self.col_slots);
        let mut screen_buf = ShapeScreenBuf {
            needles: &mut self.pack.needles,
            groups: self.literal_groups,
            regexes: &mut self.pack.regexes,
            regex_ids: self.regex_ids,
        };
        screening::screen_pushed_shape(self.root, self.pack.capabilities, &mut screen_buf);
        *self.or_groups = pushdown_facts::push_single_slot_or_groups(
            self.root,
            mem::take(self.or_groups),
            self.col_slots,
        );
        if self.has_window == Flag::Raised {
            edge_order::hoist_cheap_structural_guards_with_window(self.root);
        } else {
            edge_order::hoist_cheap_structural_guards_without_window(self.root);
        }
        let root_fact_cmp_span = match stable_root_slot(self.root, self.col_slots) {
            SlotTarget::Absent => RootFactSpanCmp::Absent,
            SlotTarget::Slot(_) => gates::extract_root_fact_cmp_span(self.root, &cond_list),
        };
        let before_join_len = cond_list.len();
        let cond_list = join_pushdown::push_join_tests(self.root, cond_list, self.col_slots);
        clause_meta::mark_keyed_order_guards(self.root, &cond_list);
        if cond_list.len() < before_join_len {
            if self.has_window == Flag::Raised {
                edge_order::hoist_cheap_structural_guards_with_window(self.root);
            } else {
                edge_order::hoist_cheap_structural_guards_without_window(self.root);
            }
        }
        edge_order::mark_row_independent_edges(self.root);
        let mut indexed_conds: Vec<(usize, CompiledCondition)> =
            cond_list.into_iter().enumerate().collect();
        indexed_conds.sort_unstable_by_key(|(idx, cond)| {
            (conditions::cond_stage(cond, self.col_slots), *idx)
        });
        let sorted_conds: Vec<CompiledCondition> =
            indexed_conds.into_iter().map(|(_, cond)| cond).collect();
        PushdownOut {
            cond_list: sorted_conds,
            root_fact_cmp_span,
        }
    }
}

/// Collects required node and token syntax kinds from `root` and all hoisted positive guard targets.
fn collect_all_required_kinds(
    root: &CompiledShape,
    hoisted_targets: &[CompiledShape],
    node_kinds: KindMask,
) -> RequiredKindCollector {
    let mut req_kinds = RequiredKindCollector {
        node_mask: EMPTY_KIND_MASK,
        node_mask_any: Flag::Lowered,
        token_mask: EMPTY_KIND_MASK,
        token_mask_any: Flag::Lowered,
        nodes: Vec::new(),
        tokens: Vec::new(),
        adj_tok: RequiredAdjacentToken::Any,
    };
    clause_meta::collect_required_kinds(root, node_kinds, &mut req_kinds);
    for guard_target in hoisted_targets {
        clause_meta::collect_required_kinds(guard_target, node_kinds, &mut req_kinds);
    }
    req_kinds
}

impl DraftAssembly<'_> {
    /// Assembles the final `DraftClause` from lowered shapes, conditions, and screening metadata.
    fn assemble(
        self,
        clause: &MatchClause,
        node_kinds: KindMask,
    ) -> Result<DraftClause, DirectCompileError> {
        let mut root = self.root;
        let policy = screening_policy::compile_policy(&clause.suppression, self.pack)?;
        let rows = row_strategy(
            &self.pre,
            clause.extent,
            &policy,
            &self.cond_list,
            &self.or_groups,
        );
        let max_root_end = match stable_root_slot(&root, &self.col_slots) {
            SlotTarget::Absent => MaxByteOffset::Unbounded,
            SlotTarget::Slot(_) => gates::extract_max_end(&root, &self.cond_list),
        };
        let derived =
            gates::derive_needles_and_flags(&mut root, node_kinds, self.pack.capabilities);
        let needs_ancestors = if self.pre.uses_index == Flag::Raised
            || self.needs_anc_capture == Flag::Raised
            || self.hoisted.needs_ancestors == Flag::Raised
            || classify::shape_needs_ancestors(&root) == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let token_root = clause_meta::build_token_root_presence(&TokenRootInputs {
            root: &root,
            node_kinds,
            needs_ancestors,
            uses_index: self.pre.uses_index,
            has_window: self.pre.has_window,
            has_anc_count_slots: self.needs_anc_capture,
            policy: &policy,
            conditions: &self.cond_list,
            or_groups: &self.or_groups,
        });
        let exclude_in_root = clause_meta::compute_exclude_in_root(
            clause.extent,
            &root,
            &self.cond_list,
            &self.or_groups,
        );
        let required_semantic = clause_semantic::extract_required_semantic(&root, &self.cond_list);
        let req_kinds =
            collect_all_required_kinds(&root, &self.hoisted.hoisted_positive_targets, node_kinds);

        Ok(DraftClause {
            clause: CompiledClause {
                rule: self.rule,
                clause_in_rule: self.clause_in_rule,
                vm: ir_builders::empty_vm_program(),
                root_needles: Box::new([]),
                token_root,
                line_spatial: clause.root.line_spatial.clone(),
                spatial_ref: ClauseSpatialRef::None,
                anc_count_queries: self.pre.anc_count_queries.into_boxed_slice(),
                extent: clause.extent,
                file_guards: self.file_guards.into_boxed_slice(),
                file_or_groups: self.file_or_groups.into_boxed_slice(),
                rows,
                conditions: self.cond_list.into_boxed_slice(),
                or_groups: self.or_groups.into_boxed_slice(),
                policy,
                literal_groups: self.literal_groups.into_boxed_slice(),
                regex_ids: self.regex_ids.into_boxed_slice(),
                needs_tokens: self.needs_tokens,
                needs_cfg: self.needs_cfg,
                uses_index: self.pre.uses_index,
                indexed_slots: self.pre.indexed_slots,
                first_byte: derived.first_byte.0,
                root_needs_tokens: derived.root_needs_tokens,
                reuses_root_tokens: self.reuses_root_tokens,
                needs_ancestors,
                exclude_in_root,
                required_semantic,
                req_node_mask: req_kinds.node_mask,
                req_node_mask_any: req_kinds.node_mask_any,
                req_token_mask: req_kinds.token_mask,
                req_token_mask_any: req_kinds.token_mask_any,
                required_node_kinds: req_kinds.nodes.into_boxed_slice(),
                required_token_kinds: req_kinds.tokens.into_boxed_slice(),
                required_adj_token_kind: req_kinds.adj_tok,
                descend_bits: DESCEND_BITS_EMPTY,
                descend_unknown: Flag::Lowered,
                scoped_guards: self.hoisted.guards,
            },
            root,
            max_end: max_root_end,
            root_fact_cmp_span: self.root_fact_cmp_span,
        })
    }
}

/// Lowers a single `MatchClause` into a `DraftClause` with pushed predicates and updated `max_kind`.
pub(super) fn compile_clause(
    rule: RuleOrdinal,
    clause_in_rule: Count,
    clause: &MatchClause,
    env: ClauseCompileEnv<'_>,
    node_kinds: KindMask,
    max_kind: Count,
) -> Result<CompiledDraftOut, DirectCompileError> {
    let ClauseCompileEnv { pack, ids } = env;
    let slots = collect_clause_slots(clause);
    let pre = scan_clause_flags(clause, &slots);
    let needs_anc_capture = if pre.anc_count_queries.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut slot_domains = BTreeMap::new();
    shape_validate::collect_slot_domains(&clause.root, node_kinds, &mut slot_domains);
    let mut ctx = ShapeCtx {
        pack,
        ids,
        node_kinds,
        slot_domains,
        max_kind,
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        literal_groups: Vec::new(),
        regex_ids: Vec::new(),
        uses_index: pre.uses_index,
        has_window: pre.has_window,
        needs_anc_capture,
        key_only_slots: slots.key_only,
    };
    let mut root = shape::compile_root_shape(&clause.root, &mut ctx)?;
    let next_max_kind = ctx.max_kind;
    let ShapeCtx {
        needs_tokens,
        mut needs_cfg,
        mut literal_groups,
        mut regex_ids,
        key_only_slots,
        ..
    } = ctx;
    let mut seen = BTreeSet::new();
    shape_validate::validate_shape(
        &root,
        &mut seen,
        pack.capabilities.multi_valued_fields,
        &key_only_slots,
    )?;
    let compiled_conds = if clause.conditions.is_empty() && clause.or_groups.is_empty() {
        CompiledClauseConds {
            file_guards: Vec::new(),
            file_or_groups: Vec::new(),
            raw_conditions: Vec::new(),
            or_groups: Vec::new(),
            col_slots: BTreeSet::new(),
            needs_cfg: Flag::Lowered,
        }
    } else {
        ClauseConditionCompiler {
            pack,
            regex_cache: &mut ids.regex_cache,
            literal_groups: &mut literal_groups,
            first_domains: collect_first_slot_domains(&clause.root, node_kinds),
            col_slots: BTreeSet::new(),
            needs_cfg: Flag::Lowered,
        }
        .compile(clause)?
    };
    if compiled_conds.needs_cfg == Flag::Raised {
        needs_cfg = Flag::Raised;
    }
    let mut or_groups = compiled_conds.or_groups;
    let pushdown = ClausePushdownState {
        root: &mut root,
        or_groups: &mut or_groups,
        col_slots: &compiled_conds.col_slots,
        has_window: pre.has_window,
        pack,
        literal_groups: &mut literal_groups,
        regex_ids: &mut regex_ids,
    }
    .run(compiled_conds.raw_conditions);
    let HoistedShape { root, outcome } =
        scoped_guards::hoist_closed_ancestor_guards(root, &mut pack.scoped_guards, node_kinds)?;
    let reuses_root_tokens = root_reuses_tokens(&root, node_kinds);
    let draft = DraftAssembly {
        pack,
        rule,
        clause_in_rule,
        pre,
        root,
        file_guards: compiled_conds.file_guards,
        file_or_groups: compiled_conds.file_or_groups,
        cond_list: pushdown.cond_list,
        or_groups,
        col_slots: compiled_conds.col_slots,
        literal_groups,
        regex_ids,
        needs_tokens,
        needs_cfg,
        needs_anc_capture,
        reuses_root_tokens,
        root_fact_cmp_span: pushdown.root_fact_cmp_span,
        hoisted: outcome,
    }
    .assemble(clause, node_kinds)?;
    Ok(CompiledDraftOut {
        draft,
        next_max_kind,
    })
}
