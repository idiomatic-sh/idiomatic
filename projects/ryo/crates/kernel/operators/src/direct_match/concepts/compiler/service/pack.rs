//! Pack-wide clause assembly, trie/gate wiring, and `DirectProgram` construction.

mod finalize;
mod helpers;
mod slots;

use super::super::types::local::{PruneOutcome, PruneStats};
use super::super::types::{
    BuiltTries, ByteBox, CommentSpec, DraftClause, NeedleInterner, PackState, ProvenEdges,
    ProvenFacts, VmOpMap,
};
use super::clause::semantic::{BindingRootMatch, classify_binding_root};
use super::{
    clause, dag_patch, fused_dispatch, gates, gates_fast_gate, profile, regex_opt, screening,
    screening_policy, trie, vm,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, EdgeId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, FusedBucket, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::binding_root::{BindingRootClause, filter_sort_key};
use crate::direct_match::schema::internal::{RegexScreenEntry, TokenRootPresence};
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgram, RuleOrdinal};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, GrammarClosure, KindBits};
use ryo_plan::pattern_plan::types::{MatchElement, MatchExtent, MatchPlan};
use ryo_relations::description::types::{BindingRootSupport, ProviderCapabilities};
use ryo_table::table::types::Count;
use std::iter;

/// Clause buckets grouped by root element type and root syntax kind.
pub(super) struct KindBuckets {
    /// All node/element clauses indexed by root syntax kind.
    by_kind: Vec<Vec<ClauseId>>,
    /// Emit node/element clauses indexed by root syntax kind.
    pub(super) emit_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude node/element clauses indexed by root syntax kind.
    pub(super) exclude_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude clauses indexed by owning rule ordinal.
    pub(super) rule_exclude_clauses: Vec<Vec<ClauseId>>,
    /// Non-flat token-root clauses indexed by root syntax kind.
    pub(super) tok_by_kind: Vec<Vec<ClauseId>>,
    /// Non-flat wildcard token-root clauses.
    pub(super) any_tok: Vec<ClauseId>,
    /// File-element clauses.
    pub(super) file_clauses: Vec<ClauseId>,
    /// Line-element clauses.
    pub(super) line_clauses: Vec<ClauseId>,
    /// Emit clauses routed directly to `SyntaxTreeServicePort::binding_nodes`.
    pub(super) binding_root_clauses: Vec<BindingRootClause>,
    /// Per-clause flag raised for entries in `binding_root_clauses`.
    binding_root_flags: Vec<Flag>,
}

impl KindBuckets {
    /// Appends `id` to the combined and emit node-kind buckets for every kind in `kinds`.
    fn push_emit_node_kinds(&mut self, id: ClauseId, kinds: &[KindBits], include_trie: Flag) {
        for &kind in kinds {
            let kidx = usize::from(u16::from(kind));
            if let Some(bucket) = self.by_kind.get_mut(kidx) {
                bucket.push(id);
            }
            if include_trie == Flag::Raised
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

    /// Partitions sorted draft clauses into kind, token, file, line, binding-root, and exclude buckets.
    fn from_drafts(
        drafts: &[DraftClause],
        rule_count: Count,
        max_kind: Count,
        binding_root_axis: BindingRootSupport,
    ) -> Result<Self, DirectCompileError> {
        let cap = drafts.len();
        let mut buckets = Self {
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
                MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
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
                    && let BindingRootMatch::Matched(br) = classify_binding_root(draft, id)
                {
                    buckets.binding_root_clauses.push(br);
                    if let Some(flag) = buckets.binding_root_flags.get_mut(idx) {
                        *flag = Flag::Raised;
                    }
                    buckets.push_emit_node_kinds(id, &draft.root.kinds, Flag::Lowered);
                } else {
                    buckets.push_emit_node_kinds(id, &draft.root.kinds, Flag::Raised);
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
            .sort_unstable_by_key(|br| (filter_sort_key(br.filter), br.cid));

        Ok(buckets)
    }
}

/// Lowers every draft clause's root shape into a bytecode `VmProgram` and compile-time `VmOpMap`.
fn lower_clauses_to_vm(
    drafts: Vec<DraftClause>,
    built: &BuiltTries,
    node_kind_mask: KindMask,
    extra_exported: &[Box<[Count]>],
) -> Result<(Vec<CompiledClause>, Vec<VmOpMap>), DirectCompileError> {
    let mut clauses = Vec::with_capacity(drafts.len());
    let mut op_maps = Vec::with_capacity(drafts.len());
    for (idx, mut draft) in drafts.into_iter().enumerate() {
        let node_only_entry = matches!(draft.clause.token_root, TokenRootPresence::NodeOnly);
        let facts = if node_only_entry {
            match built.proven_facts.get(idx) {
                Some(&proven) => proven,
                None => ProvenFacts(0),
            }
        } else {
            ProvenFacts(0)
        };
        let edges = if node_only_entry {
            match built.proven_edges.get(idx) {
                Some(&proven) => proven,
                None => ProvenEdges(0),
            }
        } else {
            ProvenEdges(0)
        };
        let track_anc_all = if draft.clause.anc_count_queries.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        let owner_dep_slots =
            slots::compute_owner_dep_slots(&draft.clause.conditions, &draft.clause.or_groups);
        let extra = extra_exported
            .get(draft.clause.rule.0)
            .map_or(&[][..], Box::as_ref);
        let live_slots = slots::compute_live_export_slots(&draft.clause, &draft.root, extra);
        let tuple_checks = slots::extract_vm_tuple_checks(&mut draft.clause);
        let (vm_prog, op_map) = vm::compile_vm(
            &mut draft.root,
            vm::VmCompileConfig {
                proven: vm::EmitProven { facts, edges },
                track_anc_all,
                owner_dep_slots,
                node_kinds: node_kind_mask,
                live_slots,
            },
            tuple_checks,
        )?;
        draft.clause.vm = vm_prog;
        draft.clause.root_needles =
            std::mem::replace(&mut draft.root.required_needles, Box::new([]));
        clauses.push(draft.clause);
        op_maps.push(op_map);
    }
    Ok((clauses, op_maps))
}

/// Flat token-root bucket partitioner indexed by syntax kind.
struct FlatTokenBuckets {
    /// Per-kind flat token-root clause buckets.
    by_kind: Vec<Vec<ClauseId>>,
    /// Wildcard flat token-root clauses.
    any: Vec<ClauseId>,
}

impl FlatTokenBuckets {
    /// Appends `id` to every syntax kind bucket listed in `kinds`.
    fn push_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            if let Some(bucket) = self.by_kind.get_mut(usize::from(u16::from(kind))) {
                bucket.push(id);
            }
        }
    }
}

/// Builds per-kind and wildcard flat token-root fused dispatch buckets.
fn build_flat_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    max_kind: Count,
) -> Result<(Box<[FusedBucket]>, FusedBucket), DirectCompileError> {
    let mut flat = FlatTokenBuckets {
        by_kind: vec![Vec::new(); max_kind.0],
        any: Vec::with_capacity(clauses.len()),
    };
    for (idx, clause) in clauses.iter().enumerate() {
        if let TokenRootPresence::Token(tr) = &clause.token_root
            && tr.flat_scope == Flag::Raised
        {
            if tr.kinds.is_empty() {
                flat.any.push(ClauseId(idx));
            } else {
                flat.push_kinds(ClauseId(idx), &tr.kinds);
            }
        }
    }
    let mut flat_token_dispatch: Vec<FusedBucket> = Vec::with_capacity(flat.by_kind.len());
    for bucket in flat.by_kind {
        flat_token_dispatch.push(fused_dispatch::build_fused_bucket(
            clauses,
            fast_gates,
            &bucket,
            fused_dispatch::BucketScope::KindIndexed,
        )?);
    }
    let flat_any_token_dispatch = fused_dispatch::build_fused_bucket(
        clauses,
        fast_gates,
        &flat.any,
        fused_dispatch::BucketScope::Unkinded,
    )?;
    Ok((
        flat_token_dispatch.into_boxed_slice(),
        flat_any_token_dispatch,
    ))
}

/// Builds per-kind and wildcard AST-owned (non-flat) token-root fused dispatch buckets.
fn build_node_token_dispatch(
    clauses: &[CompiledClause],
    fast_gates: &[ClauseFastGate],
    tok_by_kind: &[Vec<ClauseId>],
    any_tok: &[ClauseId],
) -> Result<(Box<[FusedBucket]>, FusedBucket), DirectCompileError> {
    let mut node_token_dispatch: Vec<FusedBucket> = Vec::with_capacity(tok_by_kind.len());
    for bucket in tok_by_kind {
        node_token_dispatch.push(fused_dispatch::build_fused_bucket(
            clauses,
            fast_gates,
            bucket,
            fused_dispatch::BucketScope::KindIndexed,
        )?);
    }
    let node_any_token_dispatch = fused_dispatch::build_fused_bucket(
        clauses,
        fast_gates,
        any_tok,
        fused_dispatch::BucketScope::Unkinded,
    )?;
    Ok((
        node_token_dispatch.into_boxed_slice(),
        node_any_token_dispatch,
    ))
}

/// Per-kind clause-set bitmasks passed to `screening_admit::build_admit_tables`.
struct KindClauseSets {
    /// All active emit clauses indexed by root syntax kind.
    all: Box<[ClauseSet]>,
    /// Emit clauses requiring root tokens indexed by root syntax kind.
    token: Box<[ClauseSet]>,
    /// Emit clauses reusing root tokens indexed by root syntax kind.
    reuse_tok: Box<[ClauseSet]>,
}

/// Builds the three per-kind clause-set bitmasks used by `screening_admit`.
fn build_kind_clause_sets(
    emit_by_kind: &[Vec<ClauseId>],
    clauses: &[CompiledClause],
) -> KindClauseSets {
    let to_u16 = |id: ClauseId| u16::try_from(id.0).unwrap_or(u16::MAX);
    let all: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| ClauseSet::from(bucket.iter().map(|&id| to_u16(id)).collect::<Vec<_>>()))
        .collect();
    let token: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| {
            ClauseSet::from(
                bucket
                    .iter()
                    .filter(|&&id| {
                        clauses
                            .get(id.0)
                            .is_some_and(|clause| clause.root_needs_tokens == Flag::Raised)
                    })
                    .map(|&id| to_u16(id))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let reuse_tok: Box<[ClauseSet]> = emit_by_kind
        .iter()
        .map(|bucket| {
            ClauseSet::from(
                bucket
                    .iter()
                    .filter(|&&id| {
                        clauses
                            .get(id.0)
                            .is_some_and(|clause| clause.reuses_root_tokens == Flag::Raised)
                    })
                    .map(|&id| to_u16(id))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    KindClauseSets {
        all,
        token,
        reuse_tok,
    }
}

/// Collects every needle index referenced by at least one non-lazy-recovered clause.
fn compute_eager_needles(
    clauses: &[CompiledClause],
    lazy_recovered: &FxHashSet<usize>,
) -> FxHashSet<usize> {
    let mut eager_needles: FxHashSet<usize> = FxHashSet::default();
    for id in clauses
        .iter()
        .enumerate()
        .filter(|(idx, _)| !lazy_recovered.contains(idx))
        .flat_map(|(_, clause)| clause.literal_groups.iter())
        .flat_map(|group| group.iter())
    {
        eager_needles.extend([id.0]);
    }
    eager_needles
}

/// Stateful pack compilation driver owning `PackState` across clause lowering and screening.
struct PackCompiler {
    /// Pack-wide interning and capability state.
    st: PackState,
}

impl PackCompiler {
    /// Construct initial pack compilation state with provider `capabilities`.
    fn new(capabilities: ProviderCapabilities) -> Self {
        Self {
            st: PackState {
                capabilities,
                needles: NeedleInterner {
                    items: Vec::new(),
                    index: FxHashMap::default(),
                },
                regexes: Vec::new(),
                comment_spec: CommentSpec::Absent,
                next_edge: EdgeId(1),
                scoped_guards: super::scoped_guards::ScopedGuardTable::new(),
            },
        }
    }

    /// Compiles all raw plan clauses into sorted `DraftClause`s and collects grammar node-kind metadata.
    fn compile_drafts(
        &mut self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<(Vec<DraftClause>, KindMask, Count), DirectCompileError> {
        let mut node_kind_mask = KindMask::EMPTY;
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
        for (rule, local_idx, raw) in plans.iter().enumerate().flat_map(|(rule, plan)| {
            iter::once(&plan.first)
                .chain(&plan.alternatives)
                .enumerate()
                .map(move |(local_idx, raw)| (rule, local_idx, raw))
        }) {
            if drafts.len() >= usize::from(u16::MAX) {
                return Err(DirectCompileError::InvalidCapture);
            }
            let (draft, next_max_kind) = clause::compile_clause(
                RuleOrdinal(rule),
                Count(local_idx),
                raw,
                &mut self.st,
                node_kind_mask,
                max_kind,
            )?;
            max_kind = next_max_kind;
            drafts.push(draft);
        }
        drafts.sort_unstable_by_key(slots::primary_sort_key);
        Ok((drafts, node_kind_mask, max_kind))
    }

    /// Compiles regex screen specs and prunes redundant screens when the pack has unscreened clauses.
    fn prepare_regex_and_prune(
        &self,
        drafts: &mut [DraftClause],
        buckets: &KindBuckets,
        built: &BuiltTries,
    ) -> Result<RegexPrep, DirectCompileError> {
        let mut raw_ci_words: Vec<ByteBox> = Vec::new();
        let regex_entries: Vec<RegexScreenEntry> = self
            .st
            .regexes
            .iter()
            .map(|spec| regex_opt::compile_regex_screen_entry(spec, &mut raw_ci_words))
            .collect::<Result<Vec<_>, _>>()?;
        let pack_screening = if drafts.iter().any(|draft| {
            let cl = &draft.clause;
            cl.literal_groups.is_empty()
                && cl.regex_ids.is_empty()
                && cl.file_guards.is_empty()
                && cl.file_or_groups.is_empty()
        }) {
            PackScreening::HasUnscreened
        } else {
            PackScreening::AllScreened
        };
        let outcome = match pack_screening {
            PackScreening::HasUnscreened => helpers::prune_screens_for_unscreened_pack(
                drafts,
                &buckets.by_kind,
                built,
                &self.st.needles.items,
                self.st.capabilities.escape_introducers,
                &regex_entries,
            ),
            PackScreening::AllScreened => PruneOutcome {
                lazy_recovered: FxHashSet::default(),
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
            PackScreening::AllScreened => {
                screening::compact_literal_screen::<screening::AllScreenedPack>(
                    &self.st.needles.items,
                    &eager_needles,
                    &prep.lazy_recovered,
                    self.st.capabilities.escape_introducers,
                    clauses,
                )?
            }
            PackScreening::HasUnscreened => {
                screening::compact_literal_screen::<screening::UnscreenedPack>(
                    &self.st.needles.items,
                    &eager_needles,
                    &prep.lazy_recovered,
                    self.st.capabilities.escape_introducers,
                    clauses,
                )?
            }
        };
        let regex_screen =
            helpers::build_regex_screen(prep.regex_entries, prep.raw_ci_words, clauses)?;
        let comment_grammar = helpers::compile_comment_grammar(self.st.comment_spec)?;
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

/// Stateful patcher computing per-clause fast gates and updating `SingleLeaf` trie nodes.
struct FastGatePatcher<'a> {
    /// Compiled tries whose `SingleLeaf` nodes are patched with fast gates.
    built: &'a mut BuiltTries,
}

impl FastGatePatcher<'_> {
    /// Computes per-clause fast gates and patches every `SingleLeaf` node in the trie arena.
    fn build_and_patch(&mut self, drafts: &[DraftClause]) -> Box<[ClauseFastGate]> {
        let fast_gates = drafts
            .iter()
            .zip(&self.built.fully_text_indexed)
            .map(|(draft, &text_idx)| match text_idx {
                Flag::Raised => gates_fast_gate::compute_fast_gate_indexed(draft),
                Flag::Lowered => gates_fast_gate::compute_fast_gate_unindexed(draft),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        for node in &mut self.built.arena {
            if let TrieNode::SingleLeaf { cid, gate, .. } = node
                && let Some(&fast_gate) = fast_gates.get(usize::from(*cid))
            {
                *gate = fast_gate;
            }
        }
        fast_gates
    }
}

/// Assembled whole-file screening and comment-policy structures for a compiled pack.
pub(super) struct PackScreens {
    /// Directory prefix gate derived from file guards.
    pub(super) directory_gate: crate::direct_match::schema::internal::DirectoryGate,
    /// Compacted pre-parse literal Aho-Corasick screen.
    pub(super) literal_screen: crate::direct_match::schema::internal::LiteralScreen,
    /// Compacted pre-parse regex screen.
    pub(super) regex_screen: crate::direct_match::schema::internal::RegexScreen,
    /// Compiled comment-directive grammar.
    pub(super) comment_grammar: crate::direct_match::schema::internal::CommentDirectiveGrammar,
    /// Post-pruning screening ROI summary for `ProgramProfile`.
    pub(super) screen_summary: crate::direct_match::schema::ScreenSummary,
}

/// Pack-wide file-screening coverage summary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PackScreening {
    /// Every clause has at least one pre-parse or file-level screen.
    AllScreened,
    /// At least one clause has no pre-parse or file-level screen.
    HasUnscreened,
}

/// Compiled regex screen entries, raw CI words, and per-clause lazy-recovery indices.
struct RegexPrep {
    /// Compiled whole-file regex screen entries.
    regex_entries: Vec<RegexScreenEntry>,
    /// Uncompacted case-insensitive screening words.
    raw_ci_words: Vec<ByteBox>,
    /// Whether any clause in the pack has no pre-parse or file screens.
    pack_screening: PackScreening,
    /// Clause indices where lazy literal recovery was applied.
    lazy_recovered: FxHashSet<usize>,
    /// Exact pruning counts recorded by `UnscreenedPackPruner`.
    prune_stats: PruneStats,
}

/// Compiles a pack of `MatchPlan`s against `grammar` and `capabilities` into a fused `DirectProgram`.
pub(super) fn compile_pack(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    compile_pack_with_exports(grammar, capabilities, plans, &[])
}

/// Compiles a pack of `MatchPlan`s while preserving caller-requested extra exported capture slots
/// per rule (used by Stage-1 `ExtractProgram` column projections).
pub(crate) fn compile_pack_with_exports(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plans: &[MatchPlan],
    extra_exported: &[Box<[Count]>],
) -> Result<DirectProgram, DirectCompileError> {
    let mut compiler = PackCompiler::new(capabilities);
    let (mut drafts, node_kind_mask, max_kind) = compiler.compile_drafts(grammar, plans)?;
    let buckets = KindBuckets::from_drafts(
        &drafts,
        Count(plans.len()),
        max_kind,
        capabilities.binding_root_axis,
    )?;
    gates::build_descent(grammar, max_kind, &buckets.binding_root_flags, &mut drafts);
    let mut built = trie::build_all_tries(
        &drafts,
        &buckets.emit_by_kind,
        &buckets.exclude_by_kind,
        max_kind,
        node_kind_mask,
        compiler.st.capabilities.multi_valued_fields,
        compiler.st.capabilities.binding_target_source,
    )?;
    let mut prog_profile = profile::build_profile(
        plans,
        &drafts,
        &buckets.by_kind,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    );
    let fast_gates = FastGatePatcher { built: &mut built }.build_and_patch(&drafts);
    let prep = compiler.prepare_regex_and_prune(&mut drafts, &buckets, &built)?;
    let (mut clauses, op_maps) =
        lower_clauses_to_vm(drafts, &built, node_kind_mask, extra_exported)?;
    let dag_tables = dag_patch::patch_dag_leaves(&mut built, &clauses, &fast_gates, &op_maps);
    let scoped_guards = std::mem::replace(
        &mut compiler.st.scoped_guards,
        super::scoped_guards::ScopedGuardTable::new(),
    );
    let screens = compiler.build_screens(prep, &mut clauses)?;
    prog_profile.screen_summary = screens.screen_summary;
    let body = finalize::finalize_program_body(finalize::FinalizeInputs {
        rule_count: plans.len(),
        max_kind,
        clauses,
        fast_gates,
        buckets,
        built,
        dag_tables,
        screens,
        scoped_guards,
    })?;
    Ok(DirectProgram {
        body,
        profile: prog_profile,
    })
}
