//! Profiled `WalkPassServicePort` implementation driving zero-copy preorder matching.

use super::interface::{WalkPassServicePort, WalkPassSessionServicePort};
use super::types::{PassClock, PassNodeSession, PassStamp, SpatialMask, SpatialSpan, WalkPassInput};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache};
use crate::direct_match::concepts::screener::constants::{KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND};
use crate::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::{
    TokenRootHit, TokenRootInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::trie_dispatch::interface::{
    TrieDispatchInput, TrieDispatchSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{
    AncKindsRef, BoundSlot, ClauseId, DirectBoundNode, DirectHit, DirectProgram, ExecutionProfile,
    FileContext, FileScreenFlags, KindFlagBits, MatcherBreakdown, MatcherTiming, Nanos,
    NodeIdentity, RuleOrdinal, SourceBytes, StructuralHit,
};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::{ActiveDispatch, WalkPhase, WalkProfile};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeFacts, NodeInterest, TokenSelection, WalkDecision,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::LineSpatialFilter;
use std::mem;

mod lines;

#[inline]
fn slice_span(src: SourceBytes<'_>, sp: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let lo = usize::try_from(sp.start.0).map_err(|_| WalkError::Library)?;
    let hi = usize::try_from(sp.end.0).map_err(|_| WalkError::Library)?;
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

#[inline]
const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[inline]
fn bump_idx(v: &mut Vec<Count>, idx: Count, delta: Count) {
    if v.len() <= idx.0 {
        v.resize(idx.0 + 1, Count(0));
    }
    if let Some(slot) = v.get_mut(idx.0) {
        slot.0 += delta.0;
    }
}

#[inline]
fn record_match_done(
    prof: &mut ExecutionProfile,
    dt: Nanos,
    kidx: Count,
    rule: RuleOrdinal,
    cid: ClauseId,
) {
    prof.walk.match_root_ns += dt.0;
    if prof.per_kind_match_ns.len() <= kidx.0 {
        prof.per_kind_match_ns.resize(kidx.0 + 1, 0);
    }
    if let Some(s) = prof.per_kind_match_ns.get_mut(kidx.0) {
        *s += dt.0;
    }
    if let Some(s) = prof.per_rule_ns.get_mut(rule.0) {
        *s += dt.0;
    }
    if let Some(s) = prof.per_clause_ns.get_mut(cid.0) {
        *s += dt.0;
    }
}

#[inline]
fn record_gate_ns(prof: &mut ExecutionProfile, kidx: Count, gate: Nanos) {
    prof.walk.hot_gate_ns += gate.0;
    if prof.per_kind_gate_ns.len() <= kidx.0 {
        prof.per_kind_gate_ns.resize(kidx.0 + 1, 0);
    }
    if let Some(s) = prof.per_kind_gate_ns.get_mut(kidx.0) {
        *s += gate.0;
    }
}

#[inline]
fn record_dispatch(prof: &mut ExecutionProfile, kidx: Count, rule: RuleOrdinal, cid: ClauseId) {
    prof.anchor_dispatches.0 += 1;
    bump_idx(&mut prof.per_kind_dispatches, kidx, Count(1));
    bump_idx(&mut prof.per_rule_dispatches, Count(rule.0), Count(1));
    bump_idx(&mut prof.per_clause_dispatches, Count(cid.0), Count(1));
}

#[inline]
fn record_direct_hit<Node>(
    hits: &mut Vec<StructuralHit<Node>>,
    profile: &mut WalkProfile<'_>,
    cid: ClauseId,
    rule: RuleOrdinal,
    node: Node,
    facts: NodeFacts,
) {
    hits.push(StructuralHit {
        clause: cid,
        bindings: vec![BoundSlot {
            slot: Count(0),
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            start: facts.span.start,
            end: facts.span.end,
            field_index: Count(0),
            node: DirectBoundNode::Node(node),
            anc_ref: AncKindsRef::None,
        }],
        anc_kinds: Vec::new(),
    });
    if let WalkProfile::Profiled(prof) = profile {
        record_hits(prof, rule, cid, Count(1));
    }
}

#[inline]
fn record_hits(prof: &mut ExecutionProfile, rule: RuleOrdinal, cid: ClauseId, added: Count) {
    if added.0 > 0 {
        prof.structural_hits.0 += added.0;
        bump_idx(&mut prof.per_rule_hits, Count(rule.0), added);
        bump_idx(&mut prof.per_clause_hits, Count(cid.0), added);
    }
}

#[inline]
fn clock_timing(clock: &mut PassClock) -> MatcherTiming<'_> {
    match clock {
        PassClock::Unobserved => MatcherTiming::Unobserved,
        PassClock::Recorded(bd) => MatcherTiming::Active(bd),
    }
}

#[inline]
fn merge_breakdown(dst: &mut MatcherBreakdown, src: MatcherBreakdown) {
    dst.local_ns += src.local_ns;
    dst.child_ns += src.child_ns;
    dst.desc_ns += src.desc_ns;
    dst.anc_ns += src.anc_ns;
    dst.sib_ns += src.sib_ns;
    dst.keyed_sib_ns += src.keyed_sib_ns;
}

#[inline]
fn classify_dispatch(has_n: Flag, chk_t: Flag) -> ActiveDispatch {
    match (has_n, chk_t) {
        (Flag::Raised, Flag::Raised) => ActiveDispatch::Both,
        (Flag::Raised, Flag::Lowered) => ActiveDispatch::NodeOnly,
        (Flag::Lowered, Flag::Raised) => ActiveDispatch::TokenOnly,
        (Flag::Lowered, Flag::Lowered) => ActiveDispatch::ProfileOnly,
    }
}

pub(super) struct WalkPassService<Sc, Tr, I> {
    screener: Sc,
    token_roots: Tr,
    instruments: I,
    line_starts: Vec<Count>,
    candidates: Vec<ClauseId>,
}

impl<Sc, Tr, I> WalkPassService<Sc, Tr, I>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    pub(super) fn new(screener: Sc, token_roots: Tr, instruments: I) -> Self {
        Self {
            screener,
            token_roots,
            instruments,
            line_starts: Vec::new(),
            candidates: Vec::with_capacity(16),
        }
    }

    #[inline]
    fn kind_flag(&self, kind: KindBits) -> KindFlagBits {
        let kidx = usize::from(u16::from(kind));
        let active = self.screener.active_view();
        if let Some(&kf) = active.kind_flags.get(kidx) {
            return kf;
        }
        let flags = self.screener.file_flags();
        let desc_bit = if kidx < 1024 {
            (flags.file_descend.0[kidx >> 6_u32] & (1_u64 << (kidx & 63))) != 0
        } else {
            flags.descend_unknown == Flag::Raised
        };
        KindFlagBits(if desc_bit { KF_DESCEND } else { 0_u8 })
    }

    #[inline]
    fn clause_bit_set(&self, cid: ClauseId) -> Flag {
        let active = self.screener.active_view();
        if active
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|w| (w.0 & (1_u64 << (cid.0 & 63))) != 0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    #[inline]
    fn stamp(&self, profile: &WalkProfile<'_>) -> PassStamp {
        match profile {
            WalkProfile::Quiet => PassStamp::Unobserved,
            WalkProfile::Profiled(_) => PassStamp::Recorded(Nanos(self.instruments.now_ns())),
        }
    }
}

impl<Sc, Tr, I> WalkPassServicePort for WalkPassService<Sc, Tr, I>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: TrieDispatchSessionServicePort<T::Node> + 'p,
    >
        = WalkPassReader<'a, 'p, Self, T, MS, TDS>
    where
        Self: 'p,
        'a: 'p;

    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.instruments.measure(PointName::from(module_path!()), || {
            self.screener.screen_file(program, file, src)
        })
    }

    fn file_flags(&self) -> FileScreenFlags {
        self.screener.file_flags()
    }

    fn mark_hit_rules(&mut self, program: &DirectProgram, published: &[DirectHit]) -> Flag {
        self.screener.mark_hit_rules(program, published)
    }
}

/// Per-pass preorder visitor borrowing generic `Owner`, one syntax tree, one matcher session, and one trie session.
pub(super) struct WalkPassReader<'a, 'p, Owner, T: SyntaxTreeServicePort, MS, TDS> {
    owner: &'p mut Owner,
    tree: &'p T,
    matcher: &'p mut MS,
    trie_dispatch: &'p mut TDS,
    input: WalkPassInput<'a, 'p>,
    phase: WalkPhase,
    token_plan: TokenRootPlan,
    needs_ancestors: Flag,
    hits: Vec<StructuralHit<T::Node>>,
    ancestors: Vec<AncestorFrame<T::Node>>,
    extra_anc: Vec<AncestorFrame<T::Node>>,
    token_hits: Vec<TokenRootHit<T::Node>>,
    walk_depth: Count,
    token_pruned_depth: Count,
    active_spatial_mask: KindMask,
    has_spatial: Flag,
    spatial_spans: Vec<SpatialSpan>,
}

impl<'a, 'p, Owner, T: SyntaxTreeServicePort, MS, TDS>
    WalkPassReader<'a, 'p, Owner, T, MS, TDS>
{
    pub(super) fn with(
        owner: &'p mut Owner,
        tree: &'p T,
        matcher: &'p mut MS,
        trie_dispatch: &'p mut TDS,
        input: WalkPassInput<'a, 'p>,
    ) -> Self {
        Self {
            owner,
            tree,
            matcher,
            trie_dispatch,
            input,
            phase: WalkPhase::Emit,
            token_plan: TokenRootPlan {
                check_tokens: Flag::Lowered,
                selection: TokenSelection::Only(KindMask::default()),
            },
            needs_ancestors: Flag::Lowered,
            hits: Vec::new(),
            ancestors: Vec::with_capacity(32),
            extra_anc: Vec::new(),
            token_hits: Vec::new(),
            walk_depth: Count(0),
            token_pruned_depth: Count(0),
            active_spatial_mask: KindMask::default(),
            has_spatial: Flag::Lowered,
            spatial_spans: Vec::new(),
        }
    }

    #[inline]
    fn new_clock(&self) -> PassClock {
        match self.input.profile {
            WalkProfile::Quiet => PassClock::Unobserved,
            WalkProfile::Profiled(_) => PassClock::Recorded(MatcherBreakdown::default()),
        }
    }
}

impl<'a, 'p, Owner, T: SyntaxTreeServicePort, MS, TDS>
    From<(&'p mut Owner, &'p T, &'p mut MS, &'p mut TDS, WalkPassInput<'a, 'p>)>
    for WalkPassReader<'a, 'p, Owner, T, MS, TDS>
{
    fn from(
        (owner, tree, matcher, trie_dispatch, input): (
            &'p mut Owner,
            &'p T,
            &'p mut MS,
            &'p mut TDS,
            WalkPassInput<'a, 'p>,
        ),
    ) -> Self {
        Self::with(owner, tree, matcher, trie_dispatch, input)
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
> WalkPassSessionServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>
{
    fn prepare_emit(&mut self, program: &DirectProgram) -> TokenRootPlan {
        self.owner.line_starts.clear();
        let mut tbl = Sc::TableSession::from((&mut self.owner.screener, self.tree));
        tbl.prepare_tables(program)
    }

    fn prepare_exclude(&mut self, program: &DirectProgram) -> ExcludePlan {
        let mut tbl = Sc::TableSession::from((&mut self.owner.screener, self.tree));
        tbl.prepare_exclude_tables(program)
    }

    #[inline(never)]
    fn visit_active(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        kidx: Count,
        kf: KindFlagBits,
        dispatch: ActiveDispatch,
    ) -> Result<(), WalkError> {
        let t_visit = self.owner.stamp(self.input.profile);
        if let WalkProfile::Profiled(prof) = self.input.profile {
            prof.nodes_visited.0 += 1;
            bump_idx(&mut prof.per_kind_nodes, kidx, Count(1));
        }
        let mut matcher_clock = self.new_clock();
        let has_n = matches!(dispatch, ActiveDispatch::NodeOnly | ActiveDispatch::Both);
        let chk_t = matches!(dispatch, ActiveDispatch::TokenOnly | ActiveDispatch::Both);
        if has_n || chk_t {
            self.extra_anc.clear();
            let program = self.input.program;
            let source = self.input.source;
            let nbytes = slice_span(source, facts.span)?;
            let cache_mode = if (kf.0 & KF_CACHE_TOKS) != 0 {
                RootTokenCache::Cache
            } else {
                RootTokenCache::Direct
            };
            if has_n {
                let t_node_loop = self.owner.stamp(self.input.profile);
                let kind_tries = match self.phase {
                    WalkPhase::Emit => &program.kind_tries,
                    WalkPhase::Exclude => &program.exclude_kind_tries,
                };
                let mut match_acc_ns = 0_u64;
                if let Some(&trie_id) = kind_tries.get(kidx.0)
                    && trie_is_empty(trie_id) == Flag::Lowered
                {
                    {
                        let active = self.owner.screener.active_view();
                        self.trie_dispatch.dispatch(
                            active,
                            TrieDispatchInput {
                                program,
                                source,
                                ancestors: &self.ancestors,
                                root: node,
                                root_facts: facts,
                                nbytes,
                                trie_id,
                            },
                            &mut self.owner.candidates,
                        )?;
                    }
                    let mut session_state = PassNodeSession::Idle;
                    for idx in 0..self.owner.candidates.len() {
                        let cid = self.owner.candidates[idx];
                        let c = &program.clauses[cid.0];
                        if c.direct_emit == Flag::Raised {
                            record_direct_hit(
                                &mut self.hits,
                                self.input.profile,
                                cid,
                                c.rule,
                                node,
                                facts,
                            );
                            continue;
                        }
                        if session_state == PassNodeSession::Idle {
                            self.matcher.begin_node(node, cache_mode);
                            session_state = PassNodeSession::Begun;
                        }
                        if let WalkProfile::Profiled(prof) = self.input.profile {
                            record_dispatch(prof, kidx, c.rule, cid);
                        }
                        let before_hits = self.hits.len();
                        let t_match = match self.input.profile {
                            WalkProfile::Quiet => PassStamp::Unobserved,
                            WalkProfile::Profiled(_) => {
                                PassStamp::Recorded(Nanos(self.owner.instruments.now_ns()))
                            }
                        };
                        let mut nstep = NodeStep {
                            source,
                            line_starts: &mut self.owner.line_starts,
                            base_ancestors: &self.ancestors,
                            extra_ancestors: &mut self.extra_anc,
                            line_tokens: &[],
                            timing: clock_timing(&mut matcher_clock),
                        };
                        self.matcher
                            .match_root(&mut nstep, cid, node, facts, c, &mut self.hits)?;
                        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
                            (t_match, &mut *self.input.profile)
                        {
                            let dt = self.owner.instruments.now_ns().saturating_sub(start.0);
                            match_acc_ns += dt;
                            record_match_done(prof, Nanos(dt), kidx, c.rule, cid);
                        }
                        let added = Count(self.hits.len() - before_hits);
                        if let WalkProfile::Profiled(prof) = self.input.profile {
                            record_hits(prof, c.rule, cid, added);
                        }
                    }
                }
                if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
                    (t_node_loop, &mut *self.input.profile)
                {
                    let tot = self.owner.instruments.now_ns().saturating_sub(start.0);
                    record_gate_ns(prof, kidx, Nanos(tot.saturating_sub(match_acc_ns)));
                }
            }
            if chk_t {
                let mut tok_clock = self.new_clock();
                let t_tok = self.owner.stamp(self.input.profile);
                {
                    let active = self.owner.screener.active_view();
                    let mut tr = Tr::Session::from((&mut self.owner.token_roots, self.tree));
                    tr.eval_node(
                        active,
                        TokenRootInput {
                            program,
                            source,
                            token_plan: self.token_plan,
                            node,
                            facts,
                            nbytes,
                        },
                        &mut self.token_hits,
                    )?;
                }
                for idx in 0..self.token_hits.len() {
                    let hit = self.token_hits[idx];
                    let c = &program.clauses[hit.cid.0];
                    if let WalkProfile::Profiled(prof) = self.input.profile {
                        record_dispatch(prof, kidx, c.rule, hit.cid);
                    }
                    let before_hits = self.hits.len();
                    let t_match = self.owner.stamp(self.input.profile);
                    let mut nstep = NodeStep {
                        source,
                        line_starts: &mut self.owner.line_starts,
                        base_ancestors: &self.ancestors,
                        extra_ancestors: &mut self.extra_anc,
                        line_tokens: &[],
                        timing: clock_timing(&mut tok_clock),
                    };
                    self.matcher.match_token_root(
                        &mut nstep,
                        hit.cid,
                        hit.owner,
                        hit.token,
                        hit.field_index,
                        c,
                        &mut self.hits,
                    )?;
                    if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
                        (t_match, &mut *self.input.profile)
                    {
                        let dt = self.owner.instruments.now_ns().saturating_sub(start.0);
                        record_match_done(prof, Nanos(dt), kidx, c.rule, hit.cid);
                    }
                    let added = Count(self.hits.len() - before_hits);
                    if let WalkProfile::Profiled(prof) = self.input.profile {
                        record_hits(prof, c.rule, hit.cid, added);
                    }
                }
                if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
                    (t_tok, &mut *self.input.profile)
                {
                    prof.walk.token_root_ns +=
                        self.owner.instruments.now_ns().saturating_sub(start.0);
                }
                if let (PassClock::Recorded(dst), PassClock::Recorded(src)) =
                    (&mut matcher_clock, tok_clock)
                {
                    merge_breakdown(dst, src);
                }
            }
        }
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_visit, &mut *self.input.profile)
        {
            prof.walk.visitor_ns += self.owner.instruments.now_ns().saturating_sub(start.0);
            if let PassClock::Recorded(bd) = matcher_clock {
                merge_breakdown(&mut prof.walk.matcher, bd);
            }
        }
        Ok(())
    }

    fn execute_pass(
        &mut self,
        phase: WalkPhase,
        token_selection: TokenSelection,
        tokens_active: ActiveDispatch,
    ) -> Result<Vec<StructuralHit<T::Node>>, WalkError> {
        self.phase = phase;
        self.token_plan = TokenRootPlan {
            check_tokens: if matches!(tokens_active, ActiveDispatch::TokenOnly) {
                Flag::Raised
            } else {
                Flag::Lowered
            },
            selection: token_selection,
        };
        self.hits.clear();
        self.ancestors.clear();
        self.extra_anc.clear();
        self.spatial_spans.clear();
        self.walk_depth = Count(0);
        self.token_pruned_depth = Count(0);
        self.needs_ancestors = self.owner.screener.file_flags().file_needs_ancestors;
        let program = self.input.program;
        let active_lines: Vec<ClauseId> = program
            .line_clauses
            .iter()
            .copied()
            .filter(|&cid| self.owner.clause_bit_set(cid) == Flag::Raised)
            .collect();
        let SpatialMask { mask: sp_mask, active: has_sp } =
            lines::build_spatial_mask(program, &active_lines);
        self.active_spatial_mask = sp_mask;
        self.has_spatial = has_sp;
        let t_walk = self.owner.stamp(self.input.profile);
        let tree = self.tree;
        T::Preorder::from((tree, self)).run()?;
        if !program.file_clauses.is_empty() || !active_lines.is_empty() {
            let root = self.tree.root();
            let root_facts = self.tree.node(root);
            let source = self.input.source;
            if !program.file_clauses.is_empty() {
                self.matcher.begin_node(root, RootTokenCache::Direct);
                for &cid in &program.file_clauses {
                    if self.owner.clause_bit_set(cid) == Flag::Raised {
                        let mut step = NodeStep {
                            source,
                            base_ancestors: &[],
                            extra_ancestors: &mut self.extra_anc,
                            line_starts: &mut self.owner.line_starts,
                            line_tokens: &[],
                            timing: MatcherTiming::Unobserved,
                        };
                        self.matcher.match_root(
                            &mut step,
                            cid,
                            root,
                            root_facts,
                            &program.clauses[cid.0],
                            &mut self.hits,
                        )?;
                    }
                }
            }
            if !active_lines.is_empty() {
                let owner = AncestorFrame {
                    node: root,
                    facts: root_facts,
                };
                let line_tokens = lines::collect_line_tokens(source);
                for &cid in &active_lines {
                    let clause = &program.clauses[cid.0];
                    let merged = match &clause.line_spatial {
                        LineSpatialFilter::Any => Vec::new(),
                        LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => {
                            lines::merge_matching_spans(&self.spatial_spans, ks)
                        }
                    };
                    for (line_idx, &tok) in line_tokens.iter().enumerate() {
                        if lines::line_passes_spatial(tok.span, &merged, &clause.line_spatial)
                            == Flag::Lowered
                        {
                            continue;
                        }
                        let mut step = NodeStep {
                            source,
                            base_ancestors: &[],
                            extra_ancestors: &mut self.extra_anc,
                            line_starts: &mut self.owner.line_starts,
                            line_tokens: &line_tokens,
                            timing: MatcherTiming::Unobserved,
                        };
                        self.matcher.match_token_root(
                            &mut step,
                            cid,
                            owner,
                            tok,
                            Count(line_idx),
                            clause,
                            &mut self.hits,
                        )?;
                    }
                }
            }
        }
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_walk, &mut *self.input.profile)
        {
            prof.walk.total_walk_ns += self.owner.instruments.now_ns().saturating_sub(start.0);
        }
        Ok(mem::take(&mut self.hits))
    }
}

impl<
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
> PreorderVisitorServicePort<T::Node>
    for WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if matches!(self.input.profile, WalkProfile::Profiled(_))
            || (self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0)
            || (self.has_spatial == Flag::Raised && self.active_spatial_mask[kind] == Flag::Raised)
        {
            return NodeInterest::Visit;
        }
        let kf = self.owner.kind_flag(kind);
        if (kf.0 & (KF_ACTIVE | KF_DESCEND)) == 0 {
            NodeInterest::SkipSubtree
        } else if (kf.0 & KF_ACTIVE) == 0 {
            if self.needs_ancestors == Flag::Lowered {
                NodeInterest::DescendOnly
            } else {
                NodeInterest::AncestorsOnly
            }
        } else {
            NodeInterest::Visit
        }
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.spatial_spans.push(SpatialSpan { kind: facts.kind, span: facts.span });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 { Flag::Raised } else { Flag::Lowered };
        let mut chk_t = if self.token_plan.check_tokens == Flag::Raised
            && self.token_pruned_depth.0 == 0
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut pruned_here = Flag::Lowered;
        if chk_t == Flag::Raised {
            let nbytes = slice_span(self.input.source, facts.span)?;
            let active = self.owner.screener.active_view();
            if self
                .owner
                .token_roots
                .subtree_may_match(self.input.program, active, nbytes)
                == Flag::Lowered
            {
                chk_t = Flag::Lowered;
                pruned_here = Flag::Raised;
            }
        }
        let profiled = matches!(self.input.profile, WalkProfile::Profiled(_));
        if profiled || has_n == Flag::Raised || chk_t == Flag::Raised {
            self.visit_active(node, facts, kidx, kf, classify_dispatch(has_n, chk_t))?;
        }
        if (kf.0 & KF_DESCEND) != 0 || chk_t == Flag::Raised || profiled {
            self.walk_depth.0 += 1;
            if pruned_here == Flag::Raised {
                self.token_pruned_depth = self.walk_depth;
            }
            if self.needs_ancestors == Flag::Raised {
                self.ancestors.push(AncestorFrame { node, facts });
            }
            Ok(WalkDecision::Descend)
        } else {
            Ok(WalkDecision::SkipSubtree)
        }
    }

    #[inline]
    fn leave(&mut self, node: T::Node) {
        if self.token_pruned_depth == self.walk_depth {
            self.token_pruned_depth = Count(0);
        }
        self.walk_depth.0 = self.walk_depth.0.saturating_sub(1);
        if self.needs_ancestors == Flag::Raised
            && self.ancestors.last().is_some_and(|f| f.node == node)
        {
            self.ancestors.truncate(self.ancestors.len().saturating_sub(1));
        }
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        if self.has_spatial == Flag::Raised && self.active_spatial_mask[facts.kind] == Flag::Raised
        {
            self.spatial_spans.push(SpatialSpan { kind: facts.kind, span: facts.span });
        }
        let kidx = Count(usize::from(u16::from(facts.kind)));
        let kf = self.owner.kind_flag(facts.kind);
        let has_n = if (kf.0 & KF_ACTIVE) != 0 { Flag::Raised } else { Flag::Lowered };
        let chk_t = if self.token_plan.check_tokens == Flag::Raised && self.token_pruned_depth.0 == 0
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        if matches!(self.input.profile, WalkProfile::Profiled(_))
            || has_n == Flag::Raised
            || chk_t == Flag::Raised
        {
            self.visit_active(node, facts, kidx, kf, classify_dispatch(has_n, chk_t))?;
        }
        Ok(())
    }
}
