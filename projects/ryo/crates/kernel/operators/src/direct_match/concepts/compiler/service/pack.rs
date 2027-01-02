//! Pack-wide clause assembly, trie/gate wiring, and `DirectProgram` construction.

use super::super::schema::{
    BindingRootMatch, CompiledDraftBatch, CompiledDraftOut, EmitTrieRoute, FinalizeInputs,
    PackScreening, PackScreens, RegexPrep,
};
use super::super::types::{
    ClauseCompileEnv, DraftClause, FastGatePatcher, KindBuckets, PackCompiler, PackIdAllocator,
    PackPruneMut, PackState, RegexScreenCompileBuf,
};
use super::{
    clause, clause_semantic, dag_emit_vm, dag_ir, gates, gates_fast_gate, pack_finalize,
    pack_prune, pack_slots, profile, regex_opt, scoped_guards, screening_compact, screening_policy,
    trie, verify, vm,
};
use crate::direct_match::concepts::binding_root::schema::FilterSortKey;
use crate::direct_match::concepts::compiler_dag_ir::schema::{ClauseIr, DagLowerInputs};
use crate::direct_match::concepts::compiler_screening::schema::NeedleCatalog;
use crate::direct_match::concepts::compiler_screening::types::{
    BindingRootSlice, CommentSpec, PruneOutcome,
};
use crate::direct_match::concepts::compiler_shape::types::ByteBox;
use crate::direct_match::concepts::compiler_trie::schema::{BuiltTries, TriePackInputs};
use crate::direct_match::concepts::compiler_vm::schema::{
    EmittedPackIr, LeafOverrideEntry, LiveSlots, TupleCheckBatch, VmCompileConfig,
};
use crate::direct_match::concepts::program_ir::schema::{TokenRootPresence, TokenRootVm};
use crate::direct_match::concepts::screen_ir::schema::{RegexScreenEntry, ScreenId};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, ClauseId, EdgeId};
use crate::direct_match::concepts::vm_trie::schema::TrieNode;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledClause, DirectProgram, DirectProgramBody, ProgramProfile, RuleOrdinal,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::EMPTY_KIND_MASK;
use ryo_language::{Flag, GrammarClosure, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, MatchExtent, MatchPlan};
use ryo_relations::description::types::{BindingRootSupport, ProviderCapabilities};
use ryo_relations::table::types::Count;
use std::iter;
use std::mem;
use std::sync::Arc;

impl KindBuckets {
    /// Appends `id` to the combined and emit node-kind buckets for every kind in `kinds`.
    fn push_emit_node_kinds(&mut self, id: ClauseId, kinds: &[KindBits], route: EmitTrieRoute) {
        for &kind in kinds {
            let kidx = usize::from(u16::from(kind));
            if let Some(bucket) = self.by_kind.get_mut(kidx) {
                bucket.push(id);
            }
            if route == EmitTrieRoute::IncludeTrie
                && let Some(bucket) = self.emit_by_kind.get_mut(kidx)
            {
                bucket.push(id);
            }
        }
    }

    /// Appends `id` to the combined and exclude node-kind buckets for every kind in `kinds`.
    fn push_exclude_node_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            let kidx = usize::from(u16::from(kind));
            if let Some(bucket) = self.by_kind.get_mut(kidx) {
                bucket.push(id);
            }
            if let Some(bucket) = self.exclude_by_kind.get_mut(kidx) {
                bucket.push(id);
            }
        }
    }

    /// Appends `id` to the non-flat token-root kind buckets for every kind in `kinds`.
    fn push_token_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            if let Some(bucket) = self.tok_by_kind.get_mut(usize::from(u16::from(kind))) {
                bucket.push(id);
            }
        }
    }
}

/// Partitions sorted draft clauses into kind, token, file, line, binding-root, and exclude buckets.
fn build_kind_buckets(
    drafts: &[DraftClause],
    rule_count: Count,
    max_kind: Count,
    binding_root_axis: BindingRootSupport,
) -> Result<KindBuckets, DirectCompileError> {
    let cap = drafts.len();
    let mut buckets = KindBuckets {
        by_kind: vec![Vec::new(); max_kind.0],
        emit_by_kind: vec![Vec::new(); max_kind.0],
        exclude_by_kind: vec![Vec::new(); max_kind.0],
        rule_exclude_clauses: vec![Vec::new(); rule_count.0],
        tok_by_kind: vec![Vec::new(); max_kind.0],
        any_tok: Vec::with_capacity(cap),
        file_clauses: Vec::with_capacity(cap),
        line_clauses: Vec::with_capacity(cap),
        binding_root_clauses: Vec::new(),
        binding_root_flags: vec![Flag::Lowered; cap],
    };

    for (idx, draft) in drafts.iter().enumerate() {
        let id = ClauseId(idx);
        let is_exclude = if matches!(
            draft.clause.extent,
            MatchExtent::Exclude(_)
                | MatchExtent::ExcludeSpan(_)
                | MatchExtent::ExcludeLine
                | MatchExtent::ExcludeBounds(..)
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if is_exclude == Flag::Raised
            && let Some(bucket) = buckets.rule_exclude_clauses.get_mut(draft.clause.rule.0)
        {
            bucket.push(id);
        }
        match draft.root.element {
            MatchElement::File => {
                buckets.file_clauses.push(id);
                continue;
            }
            MatchElement::Line => {
                buckets.line_clauses.push(id);
                continue;
            }
            MatchElement::Node | MatchElement::Element => {
                if draft.root.kinds.is_empty() {
                    return Err(DirectCompileError::WildcardRoot);
                }
            }
            MatchElement::Token => {}
        }
        if matches!(
            draft.root.element,
            MatchElement::Node | MatchElement::Element
        ) {
            if is_exclude == Flag::Raised {
                buckets.push_exclude_node_kinds(id, &draft.root.kinds);
            } else if binding_root_axis == BindingRootSupport::Supported
                && let BindingRootMatch::Matched(br) =
                    clause_semantic::classify_binding_root(draft, id)
            {
                buckets.binding_root_clauses.push(br);
                if let Some(flag) = buckets.binding_root_flags.get_mut(idx) {
                    *flag = Flag::Raised;
                }
                buckets.push_emit_node_kinds(id, &draft.root.kinds, EmitTrieRoute::BindingRootOnly);
            } else {
                buckets.push_emit_node_kinds(id, &draft.root.kinds, EmitTrieRoute::IncludeTrie);
            }
        }
        if matches!(
            &draft.clause.token_root,
            TokenRootPresence::Token(tr) if tr.flat_scope == Flag::Lowered
        ) {
            if draft.root.kinds.is_empty() {
                buckets.any_tok.push(id);
            } else {
                buckets.push_token_kinds(id, &draft.root.kinds);
            }
        }
    }
    buckets
        .binding_root_clauses
        .sort_unstable_by_key(|br| (FilterSortKey::from(br.filter), br.cid));

    Ok(buckets)
}

/// Computes per-clause flags raised for clauses routed through `emit_by_kind` or `exclude_by_kind`.
fn compute_in_dag_flags(clause_count: Count, buckets: &KindBuckets) -> Vec<Flag> {
    let mut flags = vec![Flag::Lowered; clause_count.0];
    for id in buckets
        .emit_by_kind
        .iter()
        .chain(buckets.exclude_by_kind.iter())
        .flat_map(|bucket| bucket.iter())
    {
        if let Some(flag) = flags.get_mut(id.0) {
            *flag = Flag::Raised;
        }
    }
    flags
}

/// Collects every needle identifier referenced by at least one non-lazy-recovered clause.
fn compute_eager_needles(
    clauses: &[CompiledClause],
    lazy_recovered: &FxHashSet<Count>,
) -> FxHashSet<ScreenId> {
    let mut eager_needles: FxHashSet<ScreenId> = FxHashSet::with_hasher(FxBuildHasher);
    for &id in clauses
        .iter()
        .enumerate()
        .filter(|(idx, _)| !lazy_recovered.contains(&Count(*idx)))
        .flat_map(|(_, clause)| clause.literal_groups.iter())
        .flat_map(|group| group.iter())
    {
        eager_needles.extend([id]);
    }
    eager_needles
}

impl PackCompiler {
    /// Compiles all raw plan clauses into sorted `DraftClause`s and collects grammar node-kind metadata.
    fn compile_drafts(
        &mut self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
        extra_exported: &[Box<[Count]>],
        ids: &mut PackIdAllocator,
    ) -> Result<CompiledDraftBatch, DirectCompileError> {
        let mut node_kind_mask = EMPTY_KIND_MASK;
        for closure in grammar {
            node_kind_mask.extend([KindBits(closure.root)]);
        }
        let mut max_kind = Count(
            grammar
                .iter()
                .map(|closure| usize::from(closure.root) + 1)
                .max()
                .unwrap_or(0),
        );
        let mut drafts: Vec<DraftClause> = Vec::with_capacity(plans.len());
        let mut tok_state = init_pack_state(self.st.capabilities);
        for (rule, local_idx, raw) in plans.iter().enumerate().flat_map(|(rule, plan)| {
            iter::once(&plan.first)
                .chain(&plan.alternatives)
                .enumerate()
                .map(move |(local_idx, raw)| (rule, local_idx, raw))
        }) {
            if drafts.len() >= usize::from(u16::MAX) {
                return Err(DirectCompileError::InvalidCapture);
            }
            let CompiledDraftOut {
                mut draft,
                next_max_kind,
            } = clause::compile_clause(
                RuleOrdinal(rule),
                Count(local_idx),
                raw,
                ClauseCompileEnv {
                    pack: &mut self.st,
                    ids,
                },
                node_kind_mask,
                max_kind,
            )?;
            max_kind = next_max_kind;
            if draft.root.element == MatchElement::Element
                && let TokenRootPresence::Token(meta) = &mut draft.clause.token_root
            {
                let CompiledDraftOut {
                    draft: mut tok_draft,
                    ..
                } = clause::compile_clause(
                    RuleOrdinal(rule),
                    Count(local_idx),
                    raw,
                    ClauseCompileEnv {
                        pack: &mut tok_state,
                        ids,
                    },
                    node_kind_mask,
                    max_kind,
                )?;
                let extra = match extra_exported.get(rule) {
                    Some(slice) => slice.as_ref(),
                    None => &[],
                };
                let live_slots = pack_slots::compute_live_export_slots(
                    &tok_draft.clause,
                    &tok_draft.root,
                    extra,
                );
                let tuple_checks = pack_slots::extract_vm_tuple_checks(&mut tok_draft.clause);
                let owner_dep_slots = pack_slots::compute_owner_dep_slots(
                    &tok_draft.clause.conditions,
                    &tok_draft.clause.or_groups,
                );
                let track_anc_all = if tok_draft.clause.anc_count_queries.is_empty() {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
                let token_vm = vm::compile_vm(
                    &mut tok_draft.root,
                    VmCompileConfig {
                        track_anc_all,
                        owner_dep_slots,
                        node_kinds: node_kind_mask,
                        live_slots: LiveSlots::Active(live_slots),
                    },
                    TupleCheckBatch::Checks(tuple_checks),
                )?;
                meta.vm = TokenRootVm::Dedicated(Box::new(token_vm));
            }
            drafts.push(draft);
        }
        drafts.sort_unstable_by_key(pack_slots::primary_sort_key);
        Ok(CompiledDraftBatch {
            drafts,
            node_kind_mask,
            max_kind,
        })
    }

    /// Compiles regex screen specs and prunes redundant screens when the pack has unscreened clauses.
    fn prepare_regex_and_prune(
        &self,
        mut_state: &mut PackPruneMut<'_>,
        clause_irs: &[ClauseIr],
        buckets: &KindBuckets,
        built: &BuiltTries,
    ) -> Result<RegexPrep, DirectCompileError> {
        let mut raw_ci_words: Vec<ByteBox> = Vec::new();
        let mut screen_buf = RegexScreenCompileBuf {
            ci_words: &mut raw_ci_words,
            cache: mut_state.regex_cache,
        };
        let regex_entries: Vec<RegexScreenEntry> = self
            .st
            .regexes
            .iter()
            .map(|spec| regex_opt::compile_regex_screen_entry(spec, &mut screen_buf))
            .collect::<Result<Vec<_>, _>>()?;
        let pack_screening = if mut_state.drafts.iter().any(|draft| {
            let cl = &draft.clause;
            !matches!(
                cl.extent,
                MatchExtent::Exclude(_)
                    | MatchExtent::ExcludeSpan(_)
                    | MatchExtent::ExcludeLine
                    | MatchExtent::ExcludeBounds(..)
            ) && cl.literal_groups.is_empty()
                && cl.regex_ids.is_empty()
                && cl.file_guards.is_empty()
                && cl.file_or_groups.is_empty()
        }) {
            PackScreening::HasUnscreened
        } else {
            PackScreening::AllScreened
        };
        let outcome = match pack_screening {
            PackScreening::HasUnscreened => pack_prune::prune_screens_for_unscreened_pack(
                mut_state.drafts,
                clause_irs,
                &buckets.emit_by_kind,
                built,
                &self.st.needles.items,
                self.st.capabilities.escape_introducers,
                &regex_entries,
            ),
            PackScreening::AllScreened => PruneOutcome {
                lazy_recovered: FxHashSet::with_hasher(FxBuildHasher),
                stats: profile::empty_prune_stats(),
            },
        };
        Ok(RegexPrep {
            regex_entries,
            raw_ci_words,
            pack_screening,
            lazy_recovered: outcome.lazy_recovered,
            prune_stats: outcome.stats,
        })
    }

    /// Builds directory, literal, regex, and comment screens after VM lowering.
    fn build_screens(
        self,
        prep: RegexPrep,
        clauses: &mut [CompiledClause],
    ) -> Result<PackScreens, DirectCompileError> {
        let directory_gate = screening_policy::compute_dir_gate(clauses);
        let eager_needles = compute_eager_needles(clauses, &prep.lazy_recovered);
        let literal_screen = match prep.pack_screening {
            PackScreening::AllScreened => screening_compact::compact_all_screened(
                &self.st.needles.items,
                &eager_needles,
                &prep.lazy_recovered,
                self.st.capabilities.escape_introducers,
                clauses,
            )?,
            PackScreening::HasUnscreened => screening_compact::compact_unscreened(
                &self.st.needles.items,
                &eager_needles,
                self.st.capabilities.escape_introducers,
                clauses,
            )?,
        };
        let regex_screen =
            pack_prune::build_regex_screen(prep.regex_entries, prep.raw_ci_words, clauses)?;
        let comment_grammar = pack_prune::compile_comment_grammar(self.st.comment_spec)?;
        let screen_summary = profile::build_screen_summary(
            clauses,
            &literal_screen,
            &regex_screen,
            prep.prune_stats,
        );
        Ok(PackScreens {
            directory_gate,
            literal_screen,
            regex_screen,
            comment_grammar,
            screen_summary,
        })
    }
}

impl FastGatePatcher<'_> {
    /// Finalizes text-indexed `fast_gates` and patches every `SingleLeaf` node in `self.built.arena`.
    fn apply(self, clause_irs: &[ClauseIr]) {
        for ((gate, ir), &text_idx) in self
            .fast_gates
            .iter_mut()
            .zip(clause_irs.iter())
            .zip(&self.built.fully_text_indexed)
        {
            if text_idx == Flag::Raised {
                gates_fast_gate::strip_text_indexed_fields(gate);
            }
            if matches!(ir, ClauseIr::Node(_)) {
                gates_fast_gate::strip_dag_proven_scoped_guards(gate);
            }
        }
        for node in &mut self.built.arena {
            if let TrieNode::SingleLeaf { cid, gate, .. } = node
                && let Some(&fast_gate) = self.fast_gates.get(usize::from(*cid))
            {
                *gate = fast_gate;
            }
        }
    }
}

/// Initializes an empty [`PackState`] for `capabilities`.
fn init_pack_state(capabilities: ProviderCapabilities) -> PackState {
    PackState {
        capabilities,
        needles: NeedleCatalog {
            items: Vec::new(),
            index: FxHashMap::with_hasher(FxBuildHasher),
        },
        regexes: Vec::new(),
        comment_spec: CommentSpec::Absent,
        scoped_guards: scoped_guards::new_catalog(),
    }
}

/// Initializes an empty [`PackCompiler`] for `capabilities`.
fn init_pack_compiler(capabilities: ProviderCapabilities) -> PackCompiler {
    PackCompiler {
        st: init_pack_state(capabilities),
    }
}

/// Compiles a pack of `MatchPlan`s against `grammar` and `capabilities` into a fused `DirectProgram`.
pub(super) fn compile_pack(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    compile_pack_with_exports(grammar, capabilities, plans, &[])
}

/// Attaches finalized `leaf_overrides`, builds [`DirectProgram`], and runs post-compile verification.
fn finish_verified_program(
    mut body: DirectProgramBody,
    leaf_overrides: Box<[LeafOverrideEntry]>,
    profile: ProgramProfile,
) -> Result<DirectProgram, DirectCompileError> {
    body.leaf_overrides = leaf_overrides
        .into_iter()
        .map(|entry| (entry.cid.0, entry.leaf_override))
        .collect();
    let program = DirectProgram {
        body: Arc::new(body),
        profile,
    };
    verify::verify_direct_program(&program)?;
    Ok(program)
}

/// Compiles a pack of `MatchPlan`s while preserving caller-requested extra exported capture slots
/// per rule (used by Stage-1 `ExtractProgram` column projections).
pub(super) fn compile_pack_with_exports(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plans: &[MatchPlan],
    extra_exported: &[Box<[Count]>],
) -> Result<DirectProgram, DirectCompileError> {
    let mut compiler = init_pack_compiler(capabilities);
    let mut id_alloc = PackIdAllocator {
        next_edge: EdgeId(1),
        regex_cache: regex_opt::empty_regex_cache(),
    };
    let CompiledDraftBatch {
        mut drafts,
        node_kind_mask,
        max_kind,
    } = compiler.compile_drafts(grammar, plans, extra_exported, &mut id_alloc)?;
    let buckets = build_kind_buckets(
        &drafts,
        Count(plans.len()),
        max_kind,
        capabilities.binding_root_axis,
    )?;
    gates::build_descent(
        grammar,
        max_kind,
        BindingRootSlice(&buckets.binding_root_flags),
        &mut drafts,
    );
    let mut prog_profile = profile::build_profile(
        plans,
        &drafts,
        &buckets.by_kind,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    );
    let mut fast_gates: Box<[ClauseFastGate]> = drafts
        .iter()
        .map(gates_fast_gate::compute_fast_gate_unindexed)
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let in_dag_flags = compute_in_dag_flags(Count(drafts.len()), &buckets);
    let clause_irs = dag_ir::lower_drafts_to_ir(
        &mut drafts,
        &DagLowerInputs {
            in_dag: &in_dag_flags,
            node_kinds: node_kind_mask,
            max_kind,
            multi_valued_fields: &compiler.st.capabilities.multi_valued_fields,
            extra_exported,
        },
    )?;
    let mut built = trie::build_all_tries(
        &drafts,
        &clause_irs,
        &TriePackInputs {
            emit_by_kind: &buckets.emit_by_kind,
            exclude_by_kind: &buckets.exclude_by_kind,
            max_kind,
            node_kinds: node_kind_mask,
            multi_valued_fields: compiler.st.capabilities.multi_valued_fields,
            binding_target_source: compiler.st.capabilities.binding_target_source,
        },
    )?;
    FastGatePatcher {
        fast_gates: &mut fast_gates,
        built: &mut built,
    }
    .apply(&clause_irs);
    let prep = compiler.prepare_regex_and_prune(
        &mut PackPruneMut {
            drafts: &mut drafts,
            regex_cache: &mut id_alloc.regex_cache,
        },
        &clause_irs,
        &buckets,
        &built,
    )?;
    let EmittedPackIr {
        mut clauses,
        direct_plans,
        resume_specs,
        leaf_overrides,
        slot0_only_on_root,
        coverage,
    } = dag_emit_vm::emit_vm_tails_and_patch_leaves(
        drafts,
        clause_irs,
        &mut built,
        &fast_gates,
        node_kind_mask,
    )?;
    prog_profile.dag_coverage = coverage;
    let scoped_guards = mem::replace(&mut compiler.st.scoped_guards, scoped_guards::new_catalog());
    let screens = compiler.build_screens(prep, &mut clauses)?;
    prog_profile.screen_summary = screens.screen_summary;
    let body = pack_finalize::finalize_program_body(FinalizeInputs {
        rule_count: Count(plans.len()),
        max_kind,
        clauses,
        fast_gates,
        buckets,
        built,
        direct_plans,
        resume_specs,
        slot0_only_on_root,
        screens,
        scoped_guards,
    })?;
    finish_verified_program(body, leaf_overrides, prog_profile)
}
