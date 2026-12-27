//! Precomputed file-guard deduplication groups and base-admit bitsets + trie/kind deltas.

mod deltas;

use super::super::constants::{
    KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND, WORD_BITS, WORD_MASK, WORD_SHIFT,
};
use super::super::types::AdmitTables;
use crate::direct_match::concepts::vm_ir::trie::ClauseSet;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::binding_root::BindingRootClause;
use crate::direct_match::schema::internal::{
    BaseAdmitState, CompactNodeScreen, CompactTokenScreen, FileGuardGroup, FlatLitClause,
    FlatRegexClause, SC_DESCEND_UNKNOWN, SC_HAS_TOKEN_ROOT, SC_IS_EXCLUDE, SC_NEEDS_ANCESTORS,
    SC_NEEDS_CFG, SC_NEEDS_TOKENS, ScreenId, ScreenedClauseMeta, TokenRootPresence,
};
use crate::direct_match::schema::{
    AdmittedMask, BitWord, ClauseId, CompiledClause, DescendBits, KindFlagBits, KindTokCount,
    RequiredAdjacentToken,
};
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{LineSpatialFilter, MatchExtent};
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-wide monotonic non-zero program identity counter for prepared-table cache validation.
static NEXT_PROGRAM_ID: AtomicU64 = AtomicU64::new(1);

/// Inputs required to precompute base-admit bitsets and per-clause screening deltas.
pub(super) struct AdmitTableInputs<'a> {
    /// Total number of rules in the compiled pack.
    pub(super) rule_count: Count,
    /// All compiled clauses in ordinal order.
    pub(super) clauses: &'a [CompiledClause],
    /// Live clause sets per dispatch trie node.
    pub(super) node_live: &'a [ClauseSet],
    /// Emit clauses indexed by root syntax kind.
    pub(super) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude clauses indexed by root syntax kind.
    pub(super) exclude_by_kind: &'a [Vec<ClauseId>],
    /// All active clauses indexed by root syntax kind.
    pub(super) kind_clause_sets: &'a [ClauseSet],
    /// Clauses requiring root tokens indexed by root syntax kind.
    pub(super) kind_token_sets: &'a [ClauseSet],
    /// Clauses reusing root tokens indexed by root syntax kind.
    pub(super) kind_reuse_tok_sets: &'a [ClauseSet],
    /// Emit clauses dispatched through the indexed `binding_nodes` axis.
    pub(super) binding_root_clauses: &'a [BindingRootClause],
}

/// Mutable accumulators collected while partitioning clauses into base-admitted and screened sets.
struct ClausePartitionState {
    /// Bitset of unconditionally admitted emit clauses.
    base_admitted_bits: Vec<u64>,
    /// Per-rule flag indicating an unconditionally admitted emit clause exists.
    base_rule_has_emit: Vec<Flag>,
    /// Union of descent masks across all base-admitted clauses.
    base_descend: DescendBits,
    /// Whether any base-admitted clause has an unknown descent mask.
    base_descend_unknown: Flag,
    /// Whether any base-admitted clause has a token root.
    base_has_token_roots: Flag,
    /// Whether any base-admitted clause requires token streams.
    base_needs_tokens: Flag,
    /// Whether any base-admitted clause requires control-flow analysis.
    base_needs_cfg: Flag,
    /// Whether any base-admitted clause requires ancestor tracking.
    base_needs_ancestors: Flag,
    /// Whether at least one unscreened emit clause exists.
    any_unscreened: Flag,
    /// Clause IDs evaluated dynamically during file screening.
    screened_clauses: Vec<ClauseId>,
    /// Deduplicated descent-mask pool for screened clauses.
    descend_pool: Vec<DescendBits>,
    /// O(1) deduplication map from `DescendBits` words to pool index.
    descend_index: FxHashMap<[u64; 16], usize>,
    /// Metadata for screened emit clauses.
    emit_screened_meta: Vec<ScreenedClauseMeta>,
    /// Metadata for screened exclude clauses.
    exclude_screened_meta: Vec<ScreenedClauseMeta>,
    /// Flattened literal-group headers for screened clauses.
    flat_lit_clauses: Vec<FlatLitClause>,
    /// Flattened `(start, len)` spans into `flat_lit_ids`.
    flat_lit_groups: Vec<(u32, u16)>,
    /// Flattened literal screen IDs referenced by `flat_lit_groups`.
    flat_lit_ids: Vec<u32>,
    /// Flattened regex-screen headers for screened clauses.
    flat_regex_clauses: Vec<FlatRegexClause>,
    /// Flattened regex screen IDs referenced by `flat_regex_clauses`.
    flat_regex_ids: Vec<u32>,
    /// Compact node-kind tree-screen entries.
    node_tree_screens: Vec<CompactNodeScreen>,
    /// Compact token-kind tree-screen entries.
    token_tree_screens: Vec<CompactTokenScreen>,
    /// Representative clause ID and accumulated members per file-guard equivalence group.
    file_guard_groups: Vec<(ClauseId, Vec<ClauseId>)>,
}

/// Invokes `visit` for every clause ordinal set inside `set`.
fn for_each_clause_in_set(set: &ClauseSet, mut visit: impl FnMut(usize)) {
    let mut emit_word = |word_idx: u16, mut mask: u64| {
        let base = usize::from(word_idx) << usize::from(WORD_SHIFT);
        while mask != 0 {
            let Ok(bit) = usize::try_from(mask.trailing_zeros()) else {
                break;
            };
            mask &= mask - 1;
            visit(base | bit);
        }
    };
    if set.mask0 != 0 {
        emit_word(set.word0, set.mask0);
    }
    for &(word_idx, mask) in &set.extra {
        if mask != 0 {
            emit_word(word_idx, mask);
        }
    }
}

/// Tests whether `set` intersects the `admitted` bitmask.
fn clause_set_intersects(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Flag {
    if set.mask0 == 0 {
        return Flag::Lowered;
    }
    if let Some(&word) = admitted.0.get(usize::from(set.word0))
        && (word & set.mask0) != 0
    {
        return Flag::Raised;
    }
    for &(word_idx, mask) in &set.extra {
        if let Some(&word) = admitted.0.get(usize::from(word_idx))
            && (word & mask) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Counts how many clauses in `set` are set in `admitted`.
fn clause_set_count_live(set: &ClauseSet, admitted: AdmittedMask<'_>) -> Count {
    if set.mask0 == 0 {
        return Count(0);
    }
    let mut total = match admitted.0.get(usize::from(set.word0)) {
        Some(&word) => usize::try_from((word & set.mask0).count_ones()).unwrap_or(0),
        None => 0_usize,
    };
    for &(word_idx, mask) in &set.extra {
        if let Some(&word) = admitted.0.get(usize::from(word_idx)) {
            total += usize::try_from((word & mask).count_ones()).unwrap_or(0);
        }
    }
    Count(total)
}

/// Splits a kind-mask slice into its first 4 words and a flag for nonzero upper words.
fn split_compact_mask(words: &[u64]) -> ([u64; 4], Flag) {
    let head = match words {
        [w0, w1, w2, w3, ..] => [*w0, *w1, *w2, *w3],
        _ => [0; 4],
    };
    let mut hi_nonzero = false;
    if let Some(tail) = words.get(4..) {
        for &val in tail {
            if val != 0 {
                hi_nonzero = true;
                break;
            }
        }
    }
    let tail_flag = if hi_nonzero {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    (head, tail_flag)
}

/// Compile-time clause role specialization distinguishing emit vs exclude screened clauses.
trait ScreenedClauseRole {
    /// Bitmask contribution (`0` for emit, `SC_IS_EXCLUDE` for exclude).
    const EXCLUDE_BIT: u8;

    /// Appends `meta` to the appropriate screened metadata vector.
    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta);
}

/// Screened emit clause role.
struct EmitClauseRole;

impl ScreenedClauseRole for EmitClauseRole {
    const EXCLUDE_BIT: u8 = 0;

    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta) {
        state.emit_screened_meta.push(meta);
    }
}

/// Screened exclude clause role.
struct ExcludeClauseRole;

impl ScreenedClauseRole for ExcludeClauseRole {
    const EXCLUDE_BIT: u8 = SC_IS_EXCLUDE;

    fn push_meta(state: &mut ClausePartitionState, meta: ScreenedClauseMeta) {
        state.exclude_screened_meta.push(meta);
    }
}

impl ClausePartitionState {
    /// Initializes empty partition accumulators sized for `rule_count` and `clause_count`.
    fn new(rule_count: Count, clause_count: usize) -> Self {
        Self {
            base_admitted_bits: vec![0_u64; clause_count.div_ceil(WORD_BITS)],
            base_rule_has_emit: vec![Flag::Lowered; rule_count.0],
            base_descend: DescendBits::empty(),
            base_descend_unknown: Flag::Lowered,
            base_has_token_roots: Flag::Lowered,
            base_needs_tokens: Flag::Lowered,
            base_needs_cfg: Flag::Lowered,
            base_needs_ancestors: Flag::Lowered,
            any_unscreened: Flag::Lowered,
            screened_clauses: Vec::with_capacity(clause_count),
            descend_pool: Vec::new(),
            descend_index: FxHashMap::default(),
            emit_screened_meta: Vec::new(),
            exclude_screened_meta: Vec::new(),
            flat_lit_clauses: Vec::new(),
            flat_lit_groups: Vec::new(),
            flat_lit_ids: Vec::new(),
            flat_regex_clauses: Vec::new(),
            flat_regex_ids: Vec::new(),
            node_tree_screens: Vec::new(),
            token_tree_screens: Vec::new(),
            file_guard_groups: Vec::new(),
        }
    }

    /// Inserts `cid` into an existing matching file-guard group or creates a new group.
    fn record_file_guard_group(
        &mut self,
        clauses: &[CompiledClause],
        cid: ClauseId,
        clause: &CompiledClause,
    ) {
        if clause.file_guards.is_empty() && clause.file_or_groups.is_empty() {
            return;
        }
        for (rep_cid, members) in &mut self.file_guard_groups {
            if let Some(rep) = clauses.get(rep_cid.0)
                && deltas::same_file_guards(rep, clause) == Flag::Raised
            {
                members.push(cid);
                return;
            }
        }
        self.file_guard_groups.push((cid, vec![cid]));
    }

    /// Records compact node-kind and token-kind tree-screen entries for an emit clause.
    fn record_tree_screens(&mut self, clause: &CompiledClause, cid16: u16) {
        if clause.req_node_mask_any == Flag::Raised || !clause.required_node_kinds.is_empty() {
            let (mask, hi_flag) = split_compact_mask(clause.req_node_mask.as_ref());
            self.node_tree_screens.push(CompactNodeScreen {
                cid: cid16,
                has_extra: if hi_flag == Flag::Raised || !clause.required_node_kinds.is_empty() {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                mask,
            });
        }
        if clause.req_token_mask_any == Flag::Raised
            || !clause.required_token_kinds.is_empty()
            || clause.required_adj_token_kind != RequiredAdjacentToken::Any
        {
            let (mask, hi_flag) = split_compact_mask(clause.req_token_mask.as_ref());
            self.token_tree_screens.push(CompactTokenScreen {
                cid: cid16,
                adj_tok: clause.required_adj_token_kind,
                has_extra: if hi_flag == Flag::Raised || !clause.required_token_kinds.is_empty() {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                mask,
            });
        }
    }

    /// Appends one flattened literal-screen disjunction group into `flat_lit_ids` and `flat_lit_groups`.
    fn push_flat_lit_group(&mut self, group: &[ScreenId]) -> Result<(), DirectCompileError> {
        let istart = u32::try_from(self.flat_lit_ids.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        for id in group {
            let id32 = u32::try_from(id.0)
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            self.flat_lit_ids.push(id32);
        }
        let glen = u16::try_from(group.len())
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
        self.flat_lit_groups.push((istart, glen));
        Ok(())
    }

    /// Bitwise-ORs `src` descent bits into `self.base_descend`.
    fn or_base_descend(&mut self, src: &DescendBits) {
        for (dst_word, &src_word) in self.base_descend.0.iter_mut().zip(&src.0) {
            *dst_word |= src_word;
        }
    }

    /// Records a screened clause's metadata, descent-pool index, and flattened screen IDs.
    fn record_screened_clause<R>(
        &mut self,
        idx: usize,
        clause: &CompiledClause,
    ) -> Result<(), DirectCompileError>
    where
        R: ScreenedClauseRole,
    {
        self.screened_clauses.push(ClauseId(idx));
        let descend_idx = if let Some(&existing) = self.descend_index.get(&clause.descend_bits.0) {
            existing
        } else {
            let pool_idx = self.descend_pool.len();
            self.descend_pool.push(clause.descend_bits);
            self.descend_index
                .extend([(clause.descend_bits.0, pool_idx)]);
            pool_idx
        };
        let mut flags = R::EXCLUDE_BIT;
        if clause.descend_unknown == Flag::Raised {
            flags |= SC_DESCEND_UNKNOWN;
        }
        if matches!(clause.token_root, TokenRootPresence::Token(_)) {
            flags |= SC_HAS_TOKEN_ROOT;
        }
        if clause.needs_tokens == Flag::Raised {
            flags |= SC_NEEDS_TOKENS;
        }
        if clause.needs_cfg == Flag::Raised {
            flags |= SC_NEEDS_CFG;
        }
        if clause.needs_ancestors == Flag::Raised {
            flags |= SC_NEEDS_ANCESTORS;
        }
        let cid16 = u16::try_from(idx)
            .ok()
            .filter(|&val| val < u16::MAX)
            .ok_or(DirectCompileError::InvalidCapture)?;
        let rule = u16::try_from(clause.rule.0)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        let descend_u16 = u16::try_from(descend_idx)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        R::push_meta(
            self,
            ScreenedClauseMeta {
                cid: cid16,
                rule,
                descend_idx: descend_u16,
                flags,
            },
        );
        if !clause.literal_groups.is_empty() {
            let gstart = u32::try_from(self.flat_lit_groups.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            for group in &clause.literal_groups {
                self.push_flat_lit_group(group)?;
            }
            let group_len = u16::try_from(clause.literal_groups.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            self.flat_lit_clauses.push(FlatLitClause {
                cid: cid16,
                group_start: gstart,
                group_len,
            });
        }
        if !clause.regex_ids.is_empty() {
            let rstart = u32::try_from(self.flat_regex_ids.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            for id in &clause.regex_ids {
                let id32 = u32::try_from(id.0)
                    .ok()
                    .ok_or(DirectCompileError::LiteralAutomaton)?;
                self.flat_regex_ids.push(id32);
            }
            let id_len = u16::try_from(clause.regex_ids.len())
                .ok()
                .ok_or(DirectCompileError::LiteralAutomaton)?;
            self.flat_regex_clauses.push(FlatRegexClause {
                cid: cid16,
                id_start: rstart,
                id_len,
            });
        }
        Ok(())
    }
    /// Records an unconditionally admitted emit clause into the base-admit bitsets and flags.
    fn record_base_admitted_clause(&mut self, idx: usize, clause: &CompiledClause) {
        self.any_unscreened = Flag::Raised;
        if let Some(slot) = self.base_rule_has_emit.get_mut(clause.rule.0) {
            *slot = Flag::Raised;
        }
        if let Some(word) = self
            .base_admitted_bits
            .get_mut(idx >> u32::from(WORD_SHIFT))
        {
            *word |= 1_u64 << (idx & usize::from(WORD_MASK));
        }
        self.or_base_descend(&clause.descend_bits);
        if clause.descend_unknown == Flag::Raised {
            self.base_descend_unknown = Flag::Raised;
        }
        if matches!(clause.token_root, TokenRootPresence::Token(_)) {
            self.base_has_token_roots = Flag::Raised;
        }
        if clause.needs_tokens == Flag::Raised {
            self.base_needs_tokens = Flag::Raised;
        }
        if clause.needs_cfg == Flag::Raised {
            self.base_needs_cfg = Flag::Raised;
        }
        if clause.needs_ancestors == Flag::Raised {
            self.base_needs_ancestors = Flag::Raised;
        }
    }
}

/// Precomputed base-admitted trie-live bitset and per-kind token/activity tables.
struct BaseTrieAndKindTables {
    /// Bitset of dispatch trie nodes active under unconditionally admitted clauses.
    trie_live: Vec<BitWord>,
    /// Per-kind activity and token-caching flags under base-admitted clauses.
    kind_flags: Vec<KindFlagBits>,
    /// Per-kind live token-root clause counts under base-admitted clauses.
    kind_tok_counts: Vec<KindTokCount>,
}

/// Computes base-admitted trie liveness and per-kind token/descend flags/counts.
fn build_base_trie_and_kind_tables(
    inputs: &AdmitTableInputs<'_>,
    base_admitted_bits: &[u64],
    base_descend: &DescendBits,
    base_descend_unknown: Flag,
) -> Result<BaseTrieAndKindTables, DirectCompileError> {
    let kind_count = inputs.emit_by_kind.len();
    let mut trie_live = vec![BitWord(0); inputs.node_live.len().div_ceil(WORD_BITS)];
    for (nid, set) in inputs.node_live.iter().enumerate() {
        if clause_set_intersects(set, AdmittedMask(base_admitted_bits)) == Flag::Raised
            && let Some(word) = trie_live.get_mut(nid >> u32::from(WORD_SHIFT))
        {
            word.0 |= 1_u64 << (nid & usize::from(WORD_MASK));
        }
    }
    let mut kind_flags = Vec::with_capacity(kind_count);
    let mut kind_tok_counts = Vec::with_capacity(kind_count);
    for (kidx, cset) in inputs.kind_clause_sets.iter().enumerate() {
        let tok_count = inputs.kind_token_sets.get(kidx).map_or(Count(0), |tset| {
            clause_set_count_live(tset, AdmittedMask(base_admitted_bits))
        });
        let tok_u16 = u16::try_from(tok_count.0)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)?;
        kind_tok_counts.push(KindTokCount(tok_u16));
        let mut kf = 0_u8;
        if kidx < 1024 {
            if base_descend
                .0
                .get(kidx >> u32::from(WORD_SHIFT))
                .is_some_and(|&word| (word & (1_u64 << (kidx & usize::from(WORD_MASK)))) != 0)
            {
                kf |= KF_DESCEND;
            }
        } else if base_descend_unknown == Flag::Raised {
            kf |= KF_DESCEND;
        } else {
            // Kind >= 1024 without unknown descend flag stays non-descending in base.
        }
        if clause_set_intersects(cset, AdmittedMask(base_admitted_bits)) == Flag::Raised {
            kf |= KF_ACTIVE;
            let reuses = inputs.kind_reuse_tok_sets.get(kidx).is_some_and(|rset| {
                clause_set_intersects(rset, AdmittedMask(base_admitted_bits)) == Flag::Raised
            });
            if tok_count.0 >= 2 || reuses {
                kf |= KF_CACHE_TOKS;
            }
        }
        kind_flags.push(KindFlagBits(kf));
    }
    Ok(BaseTrieAndKindTables {
        trie_live,
        kind_flags,
        kind_tok_counts,
    })
}

/// Builds deduplicated file-guard groups, base-admit bitsets, and per-clause screening deltas.
pub(super) fn build_admit_tables(
    inputs: &AdmitTableInputs<'_>,
) -> Result<AdmitTables, DirectCompileError> {
    let mut state = ClausePartitionState::new(inputs.rule_count, inputs.clauses.len());
    let mut is_binding_root = vec![Flag::Lowered; inputs.clauses.len()];
    let word_count = state.base_admitted_bits.len();
    let mut binding_root_bits = vec![0_u64; word_count];
    for br in inputs.binding_root_clauses {
        if let Some(flag) = is_binding_root.get_mut(br.cid.0) {
            *flag = Flag::Raised;
        }
        if let Some(word) = binding_root_bits.get_mut(br.cid.0 >> u32::from(WORD_SHIFT)) {
            *word |= 1_u64 << (br.cid.0 & usize::from(WORD_MASK));
        }
    }
    let mut semantic_screen_bits = vec![0_u64; word_count];
    let mut ast_clause_bits = vec![0_u64; word_count];
    for bucket in inputs.emit_by_kind {
        for &cid in bucket {
            if let Some(word) = ast_clause_bits.get_mut(cid.0 >> u32::from(WORD_SHIFT)) {
                *word |= 1_u64 << (cid.0 & usize::from(WORD_MASK));
            }
        }
    }
    for (idx, clause) in inputs.clauses.iter().enumerate() {
        let cid = ClauseId(idx);
        state.record_file_guard_group(inputs.clauses, cid, clause);
        let is_exclude = if matches!(
            clause.extent,
            MatchExtent::Exclude(_) | MatchExtent::ExcludeSpan(_)
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let has_semantic = if clause.required_semantic.is_empty() == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if is_exclude == Flag::Lowered {
            let cid16 = u16::try_from(idx)
                .ok()
                .filter(|&val| val < u16::MAX)
                .ok_or(DirectCompileError::InvalidCapture)?;
            state.record_tree_screens(clause, cid16);
            if has_semantic == Flag::Raised
                && let Some(word) = semantic_screen_bits.get_mut(idx >> u32::from(WORD_SHIFT))
            {
                *word |= 1_u64 << (idx & usize::from(WORD_MASK));
            }
            let needs_preorder_other = matches!(
                &clause.token_root,
                TokenRootPresence::Token(tr) if tr.flat_scope == Flag::Lowered
            ) || !matches!(clause.line_spatial, LineSpatialFilter::Any);
            if needs_preorder_other
                && let Some(word) = ast_clause_bits.get_mut(idx >> u32::from(WORD_SHIFT))
            {
                *word |= 1_u64 << (idx & usize::from(WORD_MASK));
            }
        }
        let is_br = is_binding_root.get(idx).copied() == Some(Flag::Raised);
        if is_exclude == Flag::Lowered
            && has_semantic == Flag::Lowered
            && !is_br
            && clause.file_guards.is_empty()
            && clause.file_or_groups.is_empty()
            && clause.literal_groups.is_empty()
            && clause.regex_ids.is_empty()
        {
            state.record_base_admitted_clause(idx, clause);
        } else if is_exclude == Flag::Raised {
            state.record_screened_clause::<ExcludeClauseRole>(idx, clause)?;
        } else {
            state.record_screened_clause::<EmitClauseRole>(idx, clause)?;
        }
    }
    let base_tables = build_base_trie_and_kind_tables(
        inputs,
        &state.base_admitted_bits,
        &state.base_descend,
        state.base_descend_unknown,
    )?;
    let deltas = deltas::build_delta_tables(
        inputs,
        &state.screened_clauses,
        &base_tables.trie_live,
        &base_tables.kind_flags,
    )?;
    assemble_admit_tables(
        state,
        base_tables,
        deltas,
        inputs.clauses.len(),
        SemanticAdmitMasks {
            semantic_screen: semantic_screen_bits.into_boxed_slice(),
            binding_root: binding_root_bits.into_boxed_slice(),
            ast_clauses: ast_clause_bits.into_boxed_slice(),
        },
    )
}

/// Packed per-clause bitmasks controlling semantic-summary screening and binding-root dispatch.
struct SemanticAdmitMasks {
    /// Emit clauses having a non-empty `required_semantic` summary mask.
    semantic_screen: Box<[u64]>,
    /// Emit clauses dispatched through `binding_root_clauses`.
    binding_root: Box<[u64]>,
    /// Emit clauses requiring a preorder AST traversal.
    ast_clauses: Box<[u64]>,
}

/// Finalizes partitioned clause state, base tables, and screening deltas into `AdmitTables`.
fn assemble_admit_tables(
    state: ClausePartitionState,
    base_tables: BaseTrieAndKindTables,
    deltas: deltas::DeltaTables,
    clause_count: usize,
    sem_masks: SemanticAdmitMasks,
) -> Result<AdmitTables, DirectCompileError> {
    let descend_words = state.base_descend.0.len();
    let word_count = state.base_admitted_bits.len();
    let node_idx = deltas::build_clause_slot_index(
        clause_count,
        word_count,
        state
            .node_tree_screens
            .iter()
            .map(|entry| usize::from(entry.cid)),
    )?;
    let token_idx = deltas::build_clause_slot_index(
        clause_count,
        word_count,
        state
            .token_tree_screens
            .iter()
            .map(|entry| usize::from(entry.cid)),
    )?;
    let delta_idx = deltas::build_clause_slot_index(
        clause_count,
        word_count,
        deltas.screened_deltas.iter().map(|delta| delta.clause.0),
    )?;
    let admitted_bits: Box<[BitWord]> = state.base_admitted_bits.into_iter().map(BitWord).collect();
    let file_guard_groups: Box<[FileGuardGroup]> = state
        .file_guard_groups
        .into_iter()
        .map(|(representative, members)| FileGuardGroup {
            representative,
            members: Box::from_iter(members),
        })
        .collect();

    let program_id = NEXT_PROGRAM_ID.fetch_add(1, Ordering::Relaxed);
    let base_admit = BaseAdmitState {
        program_id,
        admitted_bits,
        base_rule_has_emit: state.base_rule_has_emit.into_boxed_slice(),
        descend_bits: state.base_descend,
        descend_words,
        descend_unknown: state.base_descend_unknown,
        has_token_roots: state.base_has_token_roots,
        needs_tokens: state.base_needs_tokens,
        needs_cfg: state.base_needs_cfg,
        needs_ancestors: state.base_needs_ancestors,
        any_unscreened: state.any_unscreened,
        trie_live: base_tables.trie_live.into_boxed_slice(),
        kind_flags: base_tables.kind_flags.into_boxed_slice(),
        kind_tok_counts: base_tables.kind_tok_counts.into_boxed_slice(),
        descend_pool: state.descend_pool.into_boxed_slice(),
        emit_screened_meta: state.emit_screened_meta.into_boxed_slice(),
        exclude_screened_meta: state.exclude_screened_meta.into_boxed_slice(),
        flat_lit_clauses: state.flat_lit_clauses.into_boxed_slice(),
        flat_lit_groups: state.flat_lit_groups.into_boxed_slice(),
        flat_lit_ids: state.flat_lit_ids.into_boxed_slice(),
        flat_regex_clauses: state.flat_regex_clauses.into_boxed_slice(),
        flat_regex_ids: state.flat_regex_ids.into_boxed_slice(),
        node_tree_screens: state.node_tree_screens.into_boxed_slice(),
        node_screen_bits: node_idx.bits,
        node_screen_slot: node_idx.slots,
        token_tree_screens: state.token_tree_screens.into_boxed_slice(),
        token_screen_bits: token_idx.bits,
        token_screen_slot: token_idx.slots,
        delta_trie_words: deltas.delta_trie_words.into_boxed_slice(),
        delta_kinds: deltas.delta_kinds.into_boxed_slice(),
        screened_deltas: deltas.screened_deltas.into_boxed_slice(),
        screened_delta_bits: delta_idx.bits,
        screened_delta_slot: delta_idx.slots,
        semantic_screen_bits: sem_masks.semantic_screen,
        binding_root_bits: sem_masks.binding_root,
        ast_clause_bits: sem_masks.ast_clauses,
        exclude_deltas: deltas.exclude_deltas.into_boxed_slice(),
    };
    Ok(AdmitTables {
        file_guard_groups,
        base_admit,
    })
}
