//! Pack-wide clause assembly, trie/gate wiring, and `DirectProgram` construction.

mod helpers;
mod slots;

use super::super::types::{
    AdmitTables, BuiltTries, ByteBox, CommentSpec, DraftClause, NeedleInterner, PackState,
    ProvenEdges, ProvenFacts,
};
use super::{
    clause, fused_dispatch, gates, gates_fast_gate, profile, regex_opt, screening, screening_admit,
    screening_policy, trie, vm,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, EdgeId};
use crate::direct_match::concepts::vm_ir::trie::{ClauseSet, FusedBucket, TrieNode};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, RegexScreenEntry, SpatialSetId, TokenRootPresence,
};
use crate::direct_match::schema::{
    ClauseId, CompiledClause, DirectProgram, DirectProgramBody, RuleOrdinal,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, GrammarClosure, KindBits};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchElement, MatchExtent, MatchPlan};
use ryo_relations::description::types::ProviderCapabilities;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::iter;

/// Clause buckets grouped by root element type and root syntax kind.
struct KindBuckets {
    /// All node/element clauses indexed by root syntax kind.
    by_kind: Vec<Vec<ClauseId>>,
    /// Emit node/element clauses indexed by root syntax kind.
    emit_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude node/element clauses indexed by root syntax kind.
    exclude_by_kind: Vec<Vec<ClauseId>>,
    /// Exclude clauses indexed by owning rule ordinal.
    rule_exclude_clauses: Vec<Vec<ClauseId>>,
    /// Non-flat token-root clauses indexed by root syntax kind.
    tok_by_kind: Vec<Vec<ClauseId>>,
    /// Non-flat wildcard token-root clauses.
    any_tok: Vec<ClauseId>,
    /// File-element clauses.
    file_clauses: Vec<ClauseId>,
    /// Line-element clauses.
    line_clauses: Vec<ClauseId>,
}

impl KindBuckets {
    /// Appends `id` to the combined and emit node-kind buckets for every kind in `kinds`.
    fn push_emit_node_kinds(&mut self, id: ClauseId, kinds: &[KindBits]) {
        for &kind in kinds {
            let kidx = usize::from(u16::from(kind));
            if let Some(bucket) = self.by_kind.get_mut(kidx) {
                bucket.push(id);
            }
            if let Some(bucket) = self.emit_by_kind.get_mut(kidx) {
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

    /// Partitions sorted draft clauses into kind, token, file, line, and exclude buckets.
    fn from_drafts(
        drafts: &[DraftClause],
        rule_count: Count,
        max_kind: Count,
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
                } else {
                    buckets.push_emit_node_kinds(id, &draft.root.kinds);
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

        Ok(buckets)
    }
}

/// Lowers every draft clause's root shape into a bytecode `VmProgram`.
fn lower_clauses_to_vm(
    drafts: Vec<DraftClause>,
    built: &BuiltTries,
    node_kind_mask: KindMask,
    extra_exported: &[Box<[Count]>],
) -> Result<Vec<CompiledClause>, DirectCompileError> {
    drafts
        .into_iter()
        .enumerate()
        .map(|(idx, mut draft)| {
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
            draft.clause.vm = vm::compile_vm(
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
            draft.clause.root_needles =
                std::mem::replace(&mut draft.root.required_needles, Box::new([]));
            Ok(draft.clause)
        })
        .collect()
}

/// Stateful interner deduplicating line spatial AST kind sets into dense `SpatialSetId`s.
struct SpatialSetInterner<'a> {
    /// Compiled clauses updated in place with deduplicated spatial references.
    clauses: &'a mut [CompiledClause],
}

impl SpatialSetInterner<'_> {
    /// Deduplicates line spatial AST kind sets and patches every clause's `spatial_ref`.
    fn build(self) -> Result<Box<[Box<[KindBits]>]>, DirectCompileError> {
        let mut intern: FxHashMap<Box<[KindBits]>, SpatialSetId> = FxHashMap::default();
        let mut sets: Vec<Box<[KindBits]>> = Vec::with_capacity(self.clauses.len());
        let mut norm_set: BTreeSet<KindBits> = BTreeSet::new();
        let mut norm_buf: Vec<KindBits> = Vec::new();
        for clause in self.clauses.iter_mut() {
            let (is_outside, raw_kinds) = match &clause.line_spatial {
                LineSpatialFilter::Any => {
                    clause.spatial_ref = ClauseSpatialRef::None;
                    continue;
                }
                LineSpatialFilter::Outside(kinds) => (Flag::Raised, kinds),
                LineSpatialFilter::Inside(kinds) => (Flag::Lowered, kinds),
            };
            norm_set.clear();
            norm_set.extend(raw_kinds.iter().copied());
            norm_buf.clear();
            norm_buf.extend(norm_set.iter().copied());
            let set_id = if let Some(&existing) = intern.get(norm_buf.as_slice()) {
                existing
            } else {
                let Ok(raw_id) = u16::try_from(sets.len()) else {
                    return Err(DirectCompileError::InvalidCapture);
                };
                let id = SpatialSetId(raw_id);
                sets.push(Box::<[KindBits]>::from(norm_buf.as_slice()));
                intern.extend([(Box::<[KindBits]>::from(norm_buf.as_slice()), id)]);
                id
            };
            clause.spatial_ref = if is_outside == Flag::Raised {
                ClauseSpatialRef::Outside(set_id)
            } else {
                ClauseSpatialRef::Inside(set_id)
            };
        }
        Ok(sets.into_boxed_slice())
    }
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
        let lazy_recovered = match pack_screening {
            PackScreening::HasUnscreened => helpers::prune_screens_for_unscreened_pack(
                drafts,
                &buckets.by_kind,
                built,
                &self.st.needles.items,
                &regex_entries,
            ),
            PackScreening::AllScreened => FxHashSet::default(),
        };
        Ok(RegexPrep {
            regex_entries,
            raw_ci_words,
            pack_screening,
            lazy_recovered,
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
                    clauses,
                )?
            }
            PackScreening::HasUnscreened => {
                screening::compact_literal_screen::<screening::UnscreenedPack>(
                    &self.st.needles.items,
                    &eager_needles,
                    &prep.lazy_recovered,
                    clauses,
                )?
            }
        };
        let regex_screen =
            helpers::build_regex_screen(prep.regex_entries, prep.raw_ci_words, clauses)?;
        let comment_grammar = helpers::compile_comment_grammar(self.st.comment_spec)?;
        Ok(PackScreens {
            directory_gate,
            literal_screen,
            regex_screen,
            comment_grammar,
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
struct PackScreens {
    /// Directory prefix gate derived from file guards.
    directory_gate: crate::direct_match::schema::internal::DirectoryGate,
    /// Compacted pre-parse literal Aho-Corasick screen.
    literal_screen: crate::direct_match::schema::internal::LiteralScreen,
    /// Compacted pre-parse regex screen.
    regex_screen: crate::direct_match::schema::internal::RegexScreen,
    /// Compiled comment-directive grammar.
    comment_grammar: crate::direct_match::schema::internal::CommentDirectiveGrammar,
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
}

/// Compiles a pack of `MatchPlan`s against `grammar` and `capabilities` into a fused `DirectProgram`.
pub(super) fn compile_pack(
    grammar: &[GrammarClosure],
    capabilities: ProviderCapabilities,
    plans: &[MatchPlan],
) -> Result<DirectProgram, DirectCompileError> {
    compile_pack_with_exports(grammar, capabilities, plans, &[])
}

/// Collects ordinals of all clauses whose root element is a token root.
fn collect_token_root_clauses(clauses: &[CompiledClause]) -> Box<[ClauseId]> {
    clauses
        .iter()
        .enumerate()
        .filter_map(|(idx, cl)| {
            matches!(cl.token_root, TokenRootPresence::Token(_)).then_some(ClauseId(idx))
        })
        .collect()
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
    let buckets = KindBuckets::from_drafts(&drafts, Count(plans.len()), max_kind)?;
    gates::build_descent(grammar, max_kind, &mut drafts);
    let mut built = trie::build_all_tries(
        &drafts,
        &buckets.emit_by_kind,
        &buckets.exclude_by_kind,
        max_kind,
        node_kind_mask,
        compiler.st.capabilities.multi_valued_fields,
    )?;
    let prog_profile = profile::build_profile(
        plans,
        &drafts,
        &buckets.by_kind,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    );
    let fast_gates = FastGatePatcher { built: &mut built }.build_and_patch(&drafts);
    let prep = compiler.prepare_regex_and_prune(&mut drafts, &buckets, &built)?;

    let mut clauses = lower_clauses_to_vm(drafts, &built, node_kind_mask, extra_exported)?;
    let screens = compiler.build_screens(prep, &mut clauses)?;

    let kind_sets = build_kind_clause_sets(&buckets.emit_by_kind, &clauses);
    let AdmitTables {
        file_guard_groups,
        base_admit,
    } = screening_admit::build_admit_tables(&screening_admit::AdmitTableInputs {
        rule_count: Count(plans.len()),
        clauses: &clauses,
        node_live: &built.node_live,
        emit_by_kind: &buckets.emit_by_kind,
        exclude_by_kind: &buckets.exclude_by_kind,
        kind_clause_sets: &kind_sets.all,
        kind_token_sets: &kind_sets.token,
        kind_reuse_tok_sets: &kind_sets.reuse_tok,
    })?;
    let token_root_clauses = collect_token_root_clauses(&clauses);
    let spatial_sets = SpatialSetInterner {
        clauses: &mut clauses,
    }
    .build()?;
    let (node_token_dispatch, node_any_token_dispatch) = build_node_token_dispatch(
        &clauses,
        &fast_gates,
        &buckets.tok_by_kind,
        &buckets.any_tok,
    )?;
    let (flat_token_dispatch, flat_any_token_dispatch) =
        build_flat_token_dispatch(&clauses, &fast_gates, max_kind)?;
    let line_buckets =
        fused_dispatch::build_line_dispatch(&clauses, &fast_gates, &buckets.line_clauses)?;
    let syntax_independent_rules = super::syntax_indep::compute_syntax_independent_rules(
        plans.len(),
        &clauses,
        &buckets.file_clauses,
        &buckets.line_clauses,
        &buckets.rule_exclude_clauses,
    );
    let has_anc_count_queries = if clauses.iter().any(|cl| !cl.anc_count_queries.is_empty()) {
        Flag::Raised
    } else {
        Flag::Lowered
    };

    Ok(DirectProgram {
        body: DirectProgramBody {
            clauses: clauses.into_boxed_slice(),
            fast_gates,
            trie_arena: built.arena.into_boxed_slice(),
            kind_tries: built.kind_tries,
            exclude_kind_tries: built.exclude_kind_tries,
            rule_exclude_clauses: buckets
                .rule_exclude_clauses
                .into_iter()
                .map(Vec::into_boxed_slice)
                .collect(),
            node_token_dispatch,
            node_any_token_dispatch,
            flat_token_dispatch,
            flat_any_token_dispatch,
            token_root_clauses,
            file_clauses: buckets.file_clauses.into_boxed_slice(),
            line_dispatch: line_buckets.current,
            line_prev_dispatch: line_buckets.prev,
            line_next_dispatch: line_buckets.next,
            spatial_sets,
            file_guard_groups,
            base_admit,
            directory_gate: screens.directory_gate,
            literal_screen: screens.literal_screen,
            regex_screen: screens.regex_screen,
            comment_grammar: screens.comment_grammar,
            syntax_independent_rules,
            has_anc_count_queries,
        },
        profile: prog_profile,
    })
}
