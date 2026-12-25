//! Zero-copy `PreorderVisitor` driving the contiguous arena `DispatchTrie` with inline `SingleLeaf` fast-path.

use super::screening::{self, KF_ACTIVE, KF_CACHE_TOKS, KF_DESCEND, TokenRootPlan, WorkerScratch};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache};
use crate::direct_match::schema::{
    ClauseFastGate, ClauseId, DirectProgram, ExecutionProfile, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END,
    FG_HAS_NEEDLES, FG_NEEDS_NEXT, FG_NEEDS_PREV, MatcherBreakdown, StructuralHit,
};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{PreorderVisitor, SyntaxTreeServicePort};
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, SiblingEdges, WalkDecision,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits};

const MAX_INLINE_NEEDLE_SPAN: usize = 256;

#[inline]
pub(super) fn span_bytes(source: &[u8], span: ByteSpan) -> Result<&[u8], WalkError> {
    let lo = usize::try_from(span.start.0).map_err(|_e| WalkError::Library)?;
    let hi = usize::try_from(span.end.0).map_err(|_e| WalkError::Library)?;
    source.get(lo..hi).ok_or(WalkError::Library)
}

#[inline]
const fn sib_allows(edges: SiblingEdges, gate_flags: u8) -> bool {
    if (gate_flags & FG_NEEDS_PREV) != 0 && matches!(edges, SiblingEdges::NoPrev | SiblingEdges::Neither)
    {
        return false;
    }
    if (gate_flags & FG_NEEDS_NEXT) != 0 && matches!(edges, SiblingEdges::NoNext | SiblingEdges::Neither)
    {
        return false;
    }
    true
}

pub(super) struct NodeEvalCtx<'a> {
    pub(super) nbytes: &'a [u8],
    pub(super) first_b: Option<u8>,
    pub(super) sib_edges: Option<SiblingEdges>,
    pub(super) session_begun: bool,
    pub(super) cache_mode: RootTokenCache,
    pub(super) match_acc_ns: u64,
    pub(super) mt: Option<&'a mut MatcherBreakdown>,
}

pub(super) struct DirectMatchVisitor<'a, T: SyntaxTreeServicePort, MS, I, const PROFILED: bool> {
    pub(super) program: &'a DirectProgram,
    pub(super) tree: &'a T,
    pub(super) source: &'a [u8],
    pub(super) scratch: &'a mut WorkerScratch,
    pub(super) matcher_session: MS,
    pub(super) instruments: &'a I,
    pub(super) token_plan: TokenRootPlan,
    pub(super) profile: Option<&'a mut ExecutionProfile>,
    pub(super) hits: Vec<StructuralHit<T::Node>>,
    pub(super) ancestors: Vec<AncestorFrame<T::Node>>,
    extra_anc: Vec<AncestorFrame<T::Node>>,
    pub(super) field_buf: Vec<T::Node>,
}

impl<'a, T: SyntaxTreeServicePort, MS, I: Instruments, const PROFILED: bool>
    DirectMatchVisitor<'a, T, MS, I, PROFILED>
{
    pub(super) fn new(
        program: &'a DirectProgram,
        tree: &'a T,
        source: &'a [u8],
        scratch: &'a mut WorkerScratch,
        matcher_session: MS,
        instruments: &'a I,
        token_plan: TokenRootPlan,
        profile: Option<&'a mut ExecutionProfile>,
    ) -> Self {
        Self {
            program,
            tree,
            source,
            scratch,
            matcher_session,
            instruments,
            token_plan,
            profile,
            hits: Vec::new(),
            ancestors: Vec::with_capacity(32),
            extra_anc: Vec::new(),
            field_buf: Vec::new(),
        }
    }

    #[inline]
    pub(super) fn next_gen(&mut self) -> u32 {
        self.scratch.node_gen = self.scratch.node_gen.wrapping_add(1);
        if self.scratch.node_gen == 0 {
            self.scratch.dispatched_gen.fill(0);
            self.scratch.node_gen = 1;
        }
        self.scratch.node_gen
    }
}

impl<
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    I: Instruments,
    const PROFILED: bool,
> DirectMatchVisitor<'_, T, MS, I, PROFILED>
{
    #[inline]
    pub(super) fn try_dispatch(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        ctx: &mut NodeEvalCtx<'_>,
        cid: usize,
        gate: ClauseFastGate,
        dedup_gen: u32,
    ) -> Result<(), WalkError> {
        if dedup_gen != 0 {
            let slot = &mut self.scratch.dispatched_gen[cid];
            if *slot == dedup_gen {
                return Ok(());
            }
            *slot = dedup_gen;
        }
        let nlen = ctx.nbytes.len();
        if nlen < usize::from(gate.min_len) {
            return Ok(());
        }
        if (gate.flags & (FG_NEEDS_PREV | FG_NEEDS_NEXT)) != 0 {
            let edges = *ctx
                .sib_edges
                .get_or_insert_with(|| self.tree.sibling_edges(node));
            if !sib_allows(edges, gate.flags) {
                return Ok(());
            }
        }
        if gate.needle_a != 0 && nlen <= MAX_INLINE_NEEDLE_SPAN {
            let found = if gate.needle_b != 0 {
                memchr::memchr2(gate.needle_a, gate.needle_b, ctx.nbytes).is_some()
            } else {
                memchr::memchr(gate.needle_a, ctx.nbytes).is_some()
            };
            if !found {
                return Ok(());
            }
        }
        self.dispatch_clause(node, facts, ctx, ClauseId(cid), gate)
    }

    #[inline(never)]
    fn dispatch_clause(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        ctx: &mut NodeEvalCtx<'_>,
        cid: ClauseId,
        gate: ClauseFastGate,
    ) -> Result<(), WalkError> {
        if (gate.flags & FG_HAS_MAX_END) != 0 && facts.span.end.0 > gate.max_end {
            return Ok(());
        }
        if (gate.flags & FG_HAS_FIRST_BYTE) != 0
            && let Some(b) = ctx.first_b
            && b < 128
        {
            let fb = self.program.clauses[cid.0].first_byte;
            if (fb[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0 {
                return Ok(());
            }
        }
        let c = &self.program.clauses[cid.0];
        if (gate.flags & FG_HAS_NEEDLES) != 0
            && ctx.nbytes.len() <= MAX_INLINE_NEEDLE_SPAN
            && screening::needles_ok(&c.root_needles, ctx.nbytes) == Flag::Lowered
        {
            return Ok(());
        }
        if !ctx.session_begun {
            self.matcher_session.begin_node(node, ctx.cache_mode);
            ctx.session_begun = true;
        }
        if PROFILED && let Some(p) = self.profile.as_deref_mut() {
            p.anchor_dispatches.0 += 1;
            screening::bump_rule(&mut p.per_rule_dispatches, c.rule, Count(1));
            screening::bump_idx(&mut p.per_clause_dispatches, Count(cid.0), Count(1));
        }
        let before_hits = self.hits.len();
        let t_match = PROFILED.then(|| self.instruments.now_ns());
        let mut nstep = NodeStep {
            source: self.source,
            line_starts: &mut self.scratch.line_starts,
            base_ancestors: &self.ancestors,
            extra_ancestors: &mut self.extra_anc,
            timing: if PROFILED {
                ctx.mt.as_deref_mut()
            } else {
                None
            },
        };
        self.matcher_session
            .match_root(&mut nstep, cid, node, facts, c, &mut self.hits)?;
        if PROFILED && let (Some(tm), Some(p)) = (t_match, self.profile.as_deref_mut()) {
            let dt = self.instruments.now_ns().saturating_sub(tm);
            ctx.match_acc_ns += dt;
            p.walk.match_root_ns += dt;
            if let Some(s) = p.per_rule_ns.get_mut(c.rule.0) {
                *s += dt;
            }
            if let Some(s) = p.per_clause_ns.get_mut(cid.0) {
                *s += dt;
            }
        }
        let added = self.hits.len() - before_hits;
        if added > 0 && PROFILED && let Some(p) = self.profile.as_deref_mut() {
            let count = Count(added);
            p.structural_hits.0 += count.0;
            screening::bump_rule(&mut p.per_rule_hits, c.rule, count);
            screening::bump_idx(&mut p.per_clause_hits, Count(cid.0), count);
        }
        Ok(())
    }

    #[inline(never)]
    fn eval_token_roots(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        ctx: &NodeEvalCtx<'_>,
        mt: &mut MatcherBreakdown,
    ) -> Result<(), WalkError> {
        let t_tok = PROFILED.then(|| self.instruments.now_ns());
        if screening::token_root_may_match(
            self.program,
            &self.scratch.active_token_roots,
            ctx.nbytes,
        ) == Flag::Raised
        {
            self.scratch.scratch_tokens.clear();
            self.tree
                .tokens(node, self.token_plan.selection, &mut self.scratch.scratch_tokens);
            let owner = AncestorFrame { node, facts };
            for ti in 0..self.scratch.scratch_tokens.len() {
                let tok = self.scratch.scratch_tokens[ti];
                let tk = usize::from(u16::from(tok.kind));
                for &cid in self
                    .program
                    .token_by_kind
                    .get(tk)
                    .map_or(&[][..], Box::as_ref)
                    .iter()
                    .chain(&self.program.any_token_clauses)
                {
                    if self.scratch.admitted.get(cid.0) != Some(&Flag::Raised) {
                        continue;
                    }
                    let c = &self.program.clauses[cid.0];
                    if PROFILED && let Some(p) = self.profile.as_deref_mut() {
                        p.anchor_dispatches.0 += 1;
                        screening::bump_rule(&mut p.per_rule_dispatches, c.rule, Count(1));
                        screening::bump_idx(&mut p.per_clause_dispatches, Count(cid.0), Count(1));
                    }
                    let before_hits = self.hits.len();
                    let t_match = PROFILED.then(|| self.instruments.now_ns());
                    let mut nstep = NodeStep {
                        source: self.source,
                        line_starts: &mut self.scratch.line_starts,
                        base_ancestors: &self.ancestors,
                        extra_ancestors: &mut self.extra_anc,
                        timing: PROFILED.then_some(mt),
                    };
                    self.matcher_session.match_token_root(
                        &mut nstep,
                        cid,
                        owner,
                        tok,
                        Count(ti),
                        c,
                        &mut self.hits,
                    )?;
                    if PROFILED
                        && let (Some(tm), Some(p)) = (t_match, self.profile.as_deref_mut())
                    {
                        let dt = self.instruments.now_ns().saturating_sub(tm);
                        p.walk.match_root_ns += dt;
                        if let Some(s) = p.per_rule_ns.get_mut(c.rule.0) {
                            *s += dt;
                        }
                        if let Some(s) = p.per_clause_ns.get_mut(cid.0) {
                            *s += dt;
                        }
                    }
                    let added = self.hits.len() - before_hits;
                    if added > 0 && PROFILED && let Some(p) = self.profile.as_deref_mut() {
                        let count = Count(added);
                        p.structural_hits.0 += count.0;
                        screening::bump_rule(&mut p.per_rule_hits, c.rule, count);
                        screening::bump_idx(&mut p.per_clause_hits, Count(cid.0), count);
                    }
                }
            }
        }
        if PROFILED && let (Some(t0), Some(p)) = (t_tok, self.profile.as_deref_mut()) {
            p.walk.token_root_ns += self.instruments.now_ns().saturating_sub(t0);
        }
        Ok(())
    }

    #[inline(never)]
    fn visit_active(
        &mut self,
        node: T::Node,
        facts: NodeFacts,
        kidx: usize,
        kf: u8,
        has_n: bool,
        chk_t: bool,
    ) -> Result<(), WalkError> {
        let t_visit = PROFILED.then(|| self.instruments.now_ns());
        if PROFILED && let Some(p) = self.profile.as_deref_mut() {
            p.nodes_visited.0 += 1;
        }
        let mut mt_storage = PROFILED.then(MatcherBreakdown::default);
        if has_n || chk_t {
            self.extra_anc.clear();
            let nbytes = span_bytes(self.source, facts.span)?;
            let cache_mode = if (kf & KF_CACHE_TOKS) != 0 {
                RootTokenCache::Cache
            } else {
                RootTokenCache::Direct
            };
            let mut ctx = NodeEvalCtx {
                nbytes,
                first_b: nbytes.first().copied(),
                sib_edges: None,
                session_begun: false,
                cache_mode,
                match_acc_ns: 0,
                mt: mt_storage.as_mut(),
            };
            if has_n {
                let t_node_loop = PROFILED.then(|| self.instruments.now_ns());
                if let Some(&trie) = self.program.kind_tries.get(kidx)
                    && !trie.is_empty()
                {
                    self.eval_trie(node, facts, node, facts, trie, &mut ctx, 0)?;
                }
                if self.scratch.any_kind_active == Flag::Raised
                    && !self.program.any_kind_trie.is_empty()
                {
                    self.eval_trie(
                        node,
                        facts,
                        node,
                        facts,
                        self.program.any_kind_trie,
                        &mut ctx,
                        0,
                    )?;
                }
                if PROFILED && let (Some(t0), Some(p)) = (t_node_loop, self.profile.as_deref_mut()) {
                    let tot = self.instruments.now_ns().saturating_sub(t0);
                    p.walk.hot_gate_ns += tot.saturating_sub(ctx.match_acc_ns);
                }
            }
            if chk_t {
                let mut tok_mt = MatcherBreakdown::default();
                self.eval_token_roots(node, facts, &ctx, &mut tok_mt)?;
                if PROFILED && let Some(mt) = ctx.mt.as_deref_mut() {
                    mt.local_ns += tok_mt.local_ns;
                    mt.child_ns += tok_mt.child_ns;
                    mt.desc_ns += tok_mt.desc_ns;
                    mt.anc_ns += tok_mt.anc_ns;
                    mt.sib_ns += tok_mt.sib_ns;
                    mt.keyed_sib_ns += tok_mt.keyed_sib_ns;
                }
            }
        }
        if PROFILED
            && let (Some(t0), Some(p), Some(mt)) =
                (t_visit, self.profile.as_deref_mut(), mt_storage)
        {
            p.walk.visitor_ns += self.instruments.now_ns().saturating_sub(t0);
            p.walk.matcher.local_ns += mt.local_ns;
            p.walk.matcher.child_ns += mt.child_ns;
            p.walk.matcher.desc_ns += mt.desc_ns;
            p.walk.matcher.anc_ns += mt.anc_ns;
            p.walk.matcher.sib_ns += mt.sib_ns;
            p.walk.matcher.keyed_sib_ns += mt.keyed_sib_ns;
        }
        Ok(())
    }

    #[inline]
    fn kind_flag(&self, kind: KindBits) -> u8 {
        let kidx = usize::from(u16::from(kind));
        self.scratch.kind_flags.get(kidx).copied().unwrap_or_else(|| {
            let mut b = 0_u8;
            if self.scratch.descend_unknown == Flag::Raised {
                b |= KF_DESCEND;
            }
            if self.scratch.any_kind_active == Flag::Raised {
                b |= KF_ACTIVE;
            }
            b
        })
    }
}

impl<
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    I: Instruments,
    const PROFILED: bool,
> PreorderVisitor<T::Node> for DirectMatchVisitor<'_, T, MS, I, PROFILED>
{
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        if PROFILED || self.token_plan.check_tokens == Flag::Raised {
            return NodeInterest::Visit;
        }
        let kf = self.kind_flag(kind);
        if (kf & (KF_ACTIVE | KF_DESCEND)) == 0 {
            NodeInterest::SkipSubtree
        } else if (kf & KF_ACTIVE) == 0 && self.scratch.file_needs_ancestors == Flag::Lowered {
            NodeInterest::DescendOnly
        } else {
            NodeInterest::Visit
        }
    }

    #[inline]
    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        let kidx = usize::from(u16::from(facts.kind));
        let kf = self.kind_flag(facts.kind);
        let has_n = (kf & KF_ACTIVE) != 0;
        let chk_t = self.token_plan.check_tokens == Flag::Raised;
        if PROFILED || has_n || chk_t {
            self.visit_active(node, facts, kidx, kf, has_n, chk_t)?;
        }
        if (kf & KF_DESCEND) != 0 {
            if self.scratch.file_needs_ancestors == Flag::Raised {
                self.ancestors.push(AncestorFrame { node, facts });
            }
            Ok(WalkDecision::Descend)
        } else {
            Ok(WalkDecision::SkipSubtree)
        }
    }

    #[inline]
    fn leave(&mut self, _node: T::Node) {
        if self.scratch.file_needs_ancestors == Flag::Raised {
            let _ = self.ancestors.pop();
        }
    }

    #[inline]
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let kidx = usize::from(u16::from(facts.kind));
        let kf = self.kind_flag(facts.kind);
        let has_n = (kf & KF_ACTIVE) != 0;
        let chk_t = self.token_plan.check_tokens == Flag::Raised;
        if PROFILED || has_n || chk_t {
            self.visit_active(node, facts, kidx, kf, has_n, chk_t)?;
        }
        Ok(())
    }
}
