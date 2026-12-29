//! Single-clause lowering, predicate pushdown, and root metadata derivation.

/// Clause metadata derivation helpers (required kinds, order guards, token-root metadata).
mod meta;
/// Compile-time `SemanticSummaryMask` extraction and indexed `BindingRootClause` classification.
pub(super) mod semantic;

use self::meta::{
    RequiredKindCollector, SlotReads, TokenRootInputs, build_token_root_presence,
    collect_extent_and_cond_slots, collect_required_kinds, compute_exclude_in_root,
    mark_keyed_order_guards,
};
use super::super::types::local::OrGroupSplit;
use super::super::types::{
    CompilerStr, DraftClause, PackState, RootFactSpanCmp, ShapeCtx, SlotCapabilityDomain,
};
use super::{
    classify, conditions, edge_order, gates, join_pushdown, pushdown, pushdown_facts,
    scoped_guards, screening, screening_policy, shape, shape_validate, trie_select,
};
use crate::direct_match::concepts::vm_ir::ops::VmProgram;
use crate::direct_match::concepts::vm_ir::schema::{CapturePattern, SlotTarget};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    self, ClauseSpatialRef, CompiledEdge, CompiledPolicy, CompiledShape, FactRead, MaxByteOffset,
    ScreenId,
};
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledOrGroup, DescendBits, RequiredAdjacentToken,
    RowStrategy, RuleOrdinal,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchClause, MatchExtent, MatchProperty, MatchValue,
    Navigation, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::PropertySupport;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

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
            && internal::is_borrowed_text_fact(read.property) == Flag::Raised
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

/// Bindings used for keying and positional comparisons in the clause.
struct ClauseSlots {
    /// Sibling bindings referenced only by their own equality key.
    key_only: FxHashSet<Count>,
    /// Bindings read through the field index property.
    indexed: FxHashSet<Count>,
    /// The clause also needs indices for local, non-capturing operands.
    uses_index: Flag,
}

/// Collect all positional consumers while checking which sibling keys
/// are referenced elsewhere. One indexed slot must not widen unrelated lists.
fn collect_clause_slots(clause: &MatchClause) -> ClauseSlots {
    let SlotReads {
        mut external,
        mut indexed,
    } = collect_extent_and_cond_slots(clause);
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

/// Pre-scanned clause flags derived from all conditions, OR-groups, and structural edges prior to shape lowering.
struct ClausePreScan {
    /// Whether any condition uses window or file-stream operators.
    has_window: Flag,
    /// Whether any condition, join test, or structural edge key reads `MatchProperty::FieldIndex`.
    uses_index: Flag,
    /// Sorted capture slots with an observable field ordinal.
    indexed_slots: Box<[Count]>,
    /// Deduplicated `(slot, kinds)` queries referenced by `MatchValue::AncestorCount`.
    anc_count_queries: Vec<internal::AncCountQuery>,
}

/// Scans all conditions and OR-groups in `clause` for window, field-index, and ancestor-count use.
fn scan_clause_flags(clause: &MatchClause, slots: &ClauseSlots) -> ClausePreScan {
    let mut has_window = Flag::Lowered;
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

/// Stateful compiler validating and lowering clause conditions and OR-groups.
struct ClauseConditionCompiler<'a> {
    /// Pack-wide interning and capability state.
    pack: &'a mut PackState,
    /// Per-clause literal screen groups buffer.
    literal_groups: &'a mut Vec<Box<[ScreenId]>>,
    /// First DFS pre-order capability domain per bound slot.
    first_domains: FxHashMap<Count, SlotCapabilityDomain>,
    /// Capture slots expanded by multi-row collection properties.
    col_slots: BTreeSet<Count>,
    /// Whether any compiled condition or OR-group requires CFG evaluation.
    needs_cfg: Flag,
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
            } else if self
                .pack
                .capabilities
                .supported_properties
                .support(read.property)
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
            let compiled = conditions::compile_cond(cond)?;
            if matches!(cond.left, MatchValue::Path(_)) || matches!(cond.right, MatchValue::Path(_))
            {
                if self
                    .pack
                    .capabilities
                    .supported_properties
                    .support(SyntaxProperty::FlowPath)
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
                    screening_policy::screen_pos_regex(
                        CompilerStr(pat.as_ref()),
                        &mut screening::LiteralScreenSink {
                            needles: &mut self.pack.needles,
                            groups: self.literal_groups,
                        },
                    );
                }
                raw_conditions.push(compiled);
            }
        }
        let conditions::CompiledOrGroups {
            split:
                OrGroupSplit {
                    file_or_groups,
                    or_groups,
                },
            needs_cfg: or_needs_cfg,
        } = conditions::compile_or_groups(&clause.root, &clause.or_groups)?;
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
            } else if self
                .pack
                .capabilities
                .supported_properties
                .support(read.property)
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
    for read in reads {
        if col_slots.contains(&read.slot) {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl ClausePushdownState<'_> {
    /// Runs all predicate, OR-group, join, and edge-ordering pushdowns on `self.root`.
    fn run(
        &mut self,
        mut cond_list: Vec<CompiledCondition>,
    ) -> (Vec<CompiledCondition>, RootFactSpanCmp) {
        cond_list.retain(|cond| {
            let expands_slot = reads_expand_slot(&cond.reads, self.col_slots) == Flag::Raised;
            let pushed = pushdown_facts::try_push_fact_test(self.root, cond) == Flag::Raised;
            expands_slot || !pushed
        });
        let cond_list = pushdown::push_text_op_tests(self.root, cond_list, self.col_slots);
        pushdown_facts::push_or_group_necessary_unions(self.root, self.or_groups, self.col_slots);
        screening::ShapeScreenSink {
            needles: &mut self.pack.needles,
            groups: self.literal_groups,
            regexes: &mut self.pack.regexes,
            regex_ids: self.regex_ids,
        }
        .screen_pushed_shape(self.root, self.pack.capabilities);
        *self.or_groups = pushdown_facts::push_single_slot_or_groups(
            self.root,
            std::mem::take(self.or_groups),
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
        let cond_list = join_pushdown::push_join_tests(self.root, cond_list, self.col_slots);
        mark_keyed_order_guards(self.root, &cond_list);
        if self.has_window == Flag::Raised {
            edge_order::hoist_cheap_structural_guards_with_window(self.root);
        } else {
            edge_order::hoist_cheap_structural_guards_without_window(self.root);
        }
        edge_order::mark_row_independent_edges(self.root);
        let mut indexed_conds: Vec<(usize, CompiledCondition)> =
            cond_list.into_iter().enumerate().collect();
        indexed_conds.sort_unstable_by_key(|(idx, cond)| {
            (conditions::cond_stage(cond, self.col_slots), *idx)
        });
        let sorted_conds: Vec<CompiledCondition> =
            indexed_conds.into_iter().map(|(_, cond)| cond).collect();
        (sorted_conds, root_fact_cmp_span)
    }
}

/// Finalizes derived metadata and constructs the [`DraftClause`] output.
struct DraftAssembly<'a> {
    /// Pack-wide state mutated during policy compilation.
    pack: &'a mut PackState,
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
    /// Whether any root child target is token-based and navigates siblings.
    reuses_root_tokens: Flag,
    /// Extracted root fact-vs-span comparison.
    root_fact_cmp_span: RootFactSpanCmp,
    /// Hoisted scoped ancestor guards and detached positive guard targets.
    hoisted: scoped_guards::HoistOutcome,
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
        let token_root = build_token_root_presence(&TokenRootInputs {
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
        let exclude_in_root =
            compute_exclude_in_root(clause.extent, &root, &self.cond_list, &self.or_groups);
        let required_semantic = semantic::extract_required_semantic(&root, &self.cond_list);
        let mut req_kinds = RequiredKindCollector {
            node_mask: KindMask::EMPTY,
            node_mask_any: Flag::Lowered,
            token_mask: KindMask::EMPTY,
            token_mask_any: Flag::Lowered,
            nodes: Vec::new(),
            tokens: Vec::new(),
            adj_tok: RequiredAdjacentToken::Any,
        };
        collect_required_kinds(&root, node_kinds, &mut req_kinds);
        for guard_target in &self.hoisted.hoisted_positive_targets {
            collect_required_kinds(guard_target, node_kinds, &mut req_kinds);
        }

        Ok(DraftClause {
            clause: CompiledClause {
                rule: self.rule,
                clause_in_rule: self.clause_in_rule,
                vm: VmProgram::empty(),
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
                descend_bits: DescendBits::empty(),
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
    pack: &mut PackState,
    node_kinds: KindMask,
    max_kind: Count,
) -> Result<(DraftClause, Count), DirectCompileError> {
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
    } = ClauseConditionCompiler {
        pack,
        literal_groups: &mut literal_groups,
        first_domains: collect_first_slot_domains(&clause.root, node_kinds),
        col_slots: BTreeSet::new(),
        needs_cfg: Flag::Lowered,
    }
    .compile(clause)?;
    if cond_needs_cfg == Flag::Raised {
        needs_cfg = Flag::Raised;
    }

    let (cond_list, root_fact_cmp_span) = ClausePushdownState {
        root: &mut root,
        or_groups: &mut or_groups,
        col_slots: &col_slots,
        has_window: pre.has_window,
        pack,
        literal_groups: &mut literal_groups,
        regex_ids: &mut regex_ids,
    }
    .run(raw_conditions);
    let hoisted = scoped_guards::hoist_closed_ancestor_guards(
        &mut root,
        &mut pack.scoped_guards,
        node_kinds,
    )?;
    let reuses_root_tokens = root_reuses_tokens(&root, node_kinds);
    let draft = DraftAssembly {
        pack,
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
        reuses_root_tokens,
        root_fact_cmp_span,
        hoisted,
    }
    .assemble(clause, node_kinds)?;
    Ok((draft, next_max_kind))
}
