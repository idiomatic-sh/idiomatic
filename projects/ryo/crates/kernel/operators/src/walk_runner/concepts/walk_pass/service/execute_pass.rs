//! Post-preorder root passes (binding roots, flat tokens, file clauses, and line clauses).

use super::super::constants::{
    HIT_SLAB_FLUSH_ANC_CAP, HIT_SLAB_FLUSH_BINDINGS_CAP, HIT_SLAB_FLUSH_HEADERS_CAP,
    HIT_SLAB_FLUSH_THRESHOLD, PENDING_LINES_RETAIN_CAP,
};
use super::super::interface::WalkPassServicePort;
use super::super::types::{LazyNodeFacts, PassNodeSession, SliceMark, WalkLineIndex};
use super::{WalkPassSessionService, guards, lines, local_helpers, post_walk};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagSessionServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{
    NodeStep, RootTokenCache, TokenRootAnchor, VmMatchTarget,
};
use crate::direct_match::concepts::program_ir::schema::ClauseSpatialRef;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::screener::types::TokenRootPlan;
use crate::direct_match::concepts::token_roots::interface::{
    FlatTokenInput, LineBucketQuery, LineBucketSlot, LineQueryNumber, RootScanHit,
    TokenRootsServicePort, TokenRootsSessionServicePort,
};
use crate::direct_match::concepts::vm_ir::schema::{Nanos, SourceBytes};
use crate::direct_match::schema::DirectProgram;
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::WalkPhase;
use instrumentation::Instruments as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use std::mem;

impl<
    Owner: WalkPassServicePort,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
    F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError>,
> WalkPassSessionService<'_, '_, Owner, T, MS, TDS, F>
{
    /// Capture monotonic timestamp only when profiling is active on `self.input`.
    #[inline]
    pub(super) fn prof_now(&self) -> Nanos {
        if self.input.is_profiled() == Flag::Raised {
            Nanos(self.instruments.now_ns())
        } else {
            Nanos(0)
        }
    }

    /// Reset per-pass state and return whether a preorder AST walk is required.
    pub(super) fn setup_pass_state(&mut self, phase: WalkPhase, token_plan: TokenRootPlan) -> Flag {
        let program = self.input.program;
        self.phase = phase;
        self.scratch.reset_for_pass();
        let mut active_lines = mem::take(&mut self.scratch.active_lines);
        let (setup, live_guards) = {
            let active = self.owner.screener().active_view(&self.scratch.screener);
            let flags = self.owner.screener().file_flags(&self.scratch.screener);
            let setup = post_walk::prepare_pass_setup(
                active,
                flags,
                program,
                phase,
                token_plan,
                &mut active_lines,
            );
            (setup, post_walk::compute_pass_guards(active, program))
        };
        self.scratch.active_lines = active_lines;
        let need_preorder = setup.need_preorder;
        self.state.reset_for_pass(token_plan, live_guards, setup);
        need_preorder
    }

    /// Collect surviving AST line-root candidates for one bucket into `pending_lines`.
    fn filter_ast_line_bucket(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        probe: SourceBytes<'_>,
        one_based: LineQueryNumber,
        tidx: WalkLineIndex,
        slot: LineBucketSlot,
    ) -> Result<(), WalkError> {
        let Some(&ttok) = self.scratch.line_tokens.get(tidx.0) else {
            return Ok(());
        };
        let tbytes = lines::slice_span(source, ttok.span)?;
        self.scratch.clear_candidates();
        let live_slice = match slot {
            LineBucketSlot::Current => &self.scratch.line_live.cur,
            LineBucketSlot::Prev => &self.scratch.line_live.prev,
            LineBucketSlot::Next => &self.scratch.line_live.next,
        };
        let collect_res = self.owner.token_roots().collect_line_bucket(
            LineBucketQuery {
                program,
                slot,
                live_chunks: live_slice,
                bytes: probe,
                line_number: one_based,
            },
            &mut self.scratch.candidates,
        );
        let outcome = if let Err(err) = collect_res {
            Err(err)
        } else {
            (|| -> Result<(), WalkError> {
                let len = self.scratch.candidates.0.len();
                for idx in 0..len {
                    let Some(&cid) = self.scratch.candidates.0.get(idx) else {
                        continue;
                    };
                    let active = self.owner.screener().active_view(&self.scratch.screener);
                    if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Lowered
                        || lines::line_passes_fast_gate(program, cid, ttok.span, tbytes)
                            == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(clause) = program.body.clauses.get(cid.0) else {
                        continue;
                    };
                    let spatial_ok = match clause.spatial_ref {
                        ClauseSpatialRef::None => Flag::Raised,
                        ClauseSpatialRef::Outside(set_id) => {
                            let Some(kinds) = program.body.spatial_sets.get(usize::from(set_id.0))
                            else {
                                return Err(WalkError::Library);
                            };
                            self.scratch
                                .spatial_cache
                                .line_outside(ttok.span, set_id, kinds)
                        }
                        ClauseSpatialRef::Inside(set_id) => {
                            let Some(kinds) = program.body.spatial_sets.get(usize::from(set_id.0))
                            else {
                                return Err(WalkError::Library);
                            };
                            self.scratch
                                .spatial_cache
                                .line_inside(ttok.span, set_id, kinds)
                        }
                    };
                    if spatial_ok == Flag::Raised {
                        self.scratch.pending_lines.push(RootScanHit {
                            cid,
                            token: ttok,
                            field_index: Count(tidx.0),
                        });
                    }
                }
                Ok(())
            })()
        };
        self.scratch.clear_candidates();
        outcome
    }

    /// Collect all surviving AST line-root candidate entries for one line into `pending_lines`.
    fn collect_ast_line_candidates(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        line_idx: WalkLineIndex,
    ) -> Result<(), WalkError> {
        self.scratch.pending_lines.clear();
        if self.scratch.pending_lines.capacity() > PENDING_LINES_RETAIN_CAP {
            self.scratch
                .pending_lines
                .shrink_to(PENDING_LINES_RETAIN_CAP);
        }
        self.scratch.pending_cursor = SliceMark(0);
        let Some(&tok) = self.scratch.line_tokens.get(line_idx.0) else {
            return Ok(());
        };
        let probe = lines::slice_span(source, tok.span)?;
        let one_based = LineQueryNumber::OneBased(Count(line_idx.0 + 1));
        self.filter_ast_line_bucket(
            program,
            source,
            probe,
            one_based,
            line_idx,
            LineBucketSlot::Current,
        )?;
        if local_helpers::fused_bucket_is_empty(&program.body.line_prev_dispatch) == Flag::Lowered {
            self.filter_ast_line_bucket(
                program,
                source,
                probe,
                one_based,
                WalkLineIndex(line_idx.0 + 1),
                LineBucketSlot::Prev,
            )?;
        }
        if local_helpers::fused_bucket_is_empty(&program.body.line_next_dispatch) == Flag::Lowered
            && let Some(prev_idx) = line_idx.0.checked_sub(1)
        {
            self.filter_ast_line_bucket(
                program,
                source,
                probe,
                one_based,
                WalkLineIndex(prev_idx),
                LineBucketSlot::Next,
            )?;
        }
        Ok(())
    }

    /// Execute indexed binding-root dispatch for Phase-1 emission.
    fn run_binding_roots(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> Result<(), WalkError> {
        let mut offset = 0_usize;
        for group in program
            .body
            .binding_root_clauses
            .chunk_by(|a, b| a.filter == b.filter)
        {
            let next_offset = offset + group.len();
            if let Some(first_br) = group.first()
                && post_walk::binding_group_active(
                    self.owner.screener().active_view(&self.scratch.screener),
                    group,
                ) == Flag::Raised
            {
                let node_start = SliceMark(self.state.binding_nodes.0.len());
                self.tree
                    .binding_nodes(first_br.filter, &mut self.state.binding_nodes);
                self.state.record_binding_group(
                    SliceMark(offset),
                    SliceMark(next_offset),
                    node_start,
                );
            }
            offset = next_offset;
        }
        let (mut g_idx, mut n_idx, mut c_idx, mut lazy, mut sess) = (
            0_usize,
            0_usize,
            0_usize,
            LazyNodeFacts::Unloaded,
            PassNodeSession::Idle,
        );
        while let Some(&bg) = self.state.binding_groups.get(g_idx) {
            let (abs_n, abs_c) = (bg.node_start.0 + n_idx, bg.clause_start.0 + c_idx);
            if abs_n >= bg.node_end.0 {
                g_idx += 1;
                n_idx = 0;
                c_idx = 0;
                continue;
            }
            if abs_c >= bg.clause_end.0 {
                if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
                    let mut chunk = self.state.take_pass_hits();
                    let res = (self.on_chunk)(&mut chunk);
                    local_helpers::clear_matched_hits_bounded(
                        &mut chunk,
                        Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                        Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                        Count(HIT_SLAB_FLUSH_ANC_CAP),
                    );
                    self.state.put_pass_hits(chunk);
                    res?;
                }
                n_idx += 1;
                c_idx = 0;
                lazy = LazyNodeFacts::Unloaded;
                sess = PassNodeSession::Idle;
                continue;
            }
            c_idx += 1;
            let (Some(&node), Some(br)) = (
                self.state.binding_nodes.0.get(abs_n),
                program.body.binding_root_clauses.get(abs_c),
            ) else {
                continue;
            };
            let kind = self.tree.node_kind(node);
            let active = self.owner.screener().active_view(&self.scratch.screener);
            if post_walk::clause_bit_set(active.admitted_bits, br.cid) == Flag::Lowered
                || local_helpers::root_kind_matches(&br.root_kind, kind) == Flag::Lowered
            {
                continue;
            }
            let Some(clause) = program.body.clauses.get(br.cid.0) else {
                continue;
            };
            let (facts, lead) = match lazy {
                LazyNodeFacts::Loaded { facts, first_byte } => (facts, first_byte),
                LazyNodeFacts::Unloaded => {
                    let f = self.tree.node(node);
                    let b = guards::leading_ascii_byte(source, f.span)?;
                    lazy = LazyNodeFacts::Loaded {
                        facts: f,
                        first_byte: b,
                    };
                    (f, b)
                }
            };
            if br.check_first_byte == Flag::Raised
                && lead.0 < 128
                && lines::ascii_mask_contains(clause, lead) == Flag::Lowered
            {
                continue;
            }
            if sess == PassNodeSession::Idle {
                self.state.clear_extra_anc();
                self.matcher.begin_node(node, RootTokenCache::Direct);
                sess = PassNodeSession::Begun;
            }
            let kidx = Count(usize::from(u16::from(kind)));
            self.input.on_clause_start(kidx, clause.rule, br.cid);
            let (before, ts) = (self.state.pass_headers.len(), self.prof_now());
            let mut h = self.state.take_pass_hits();
            let mut step = NodeStep {
                source,
                line_starts: &mut self.scratch.line_starts,
                base_ancestors: &[],
                base_anc_counts: &[],
                extra_ancestors: &mut self.state.extra_anc,
                line_tokens: &[],
            };
            let res = self.matcher.match_root(
                &mut VmMatchTarget {
                    step: &mut step,
                    hits: &mut h,
                },
                br.cid,
                node,
                facts,
                clause,
            );
            self.state.put_pass_hits(h);
            res?;
            self.input.record_clause_end(
                ts,
                self.prof_now(),
                kidx,
                clause.rule,
                br.cid,
                Count(self.state.pass_headers.len().saturating_sub(before)),
            );
        }
        Ok(())
    }

    /// Execute flat token-root, file-root, and line-root clauses after the preorder walk finishes.
    pub(super) fn run_post_preorder_roots(
        &mut self,
        phase: WalkPhase,
        token_plan: TokenRootPlan,
    ) -> Result<(), WalkError> {
        let (program, source) = (self.input.program, self.input.source);
        self.state.verify_balanced()?;
        if matches!(phase, WalkPhase::Emit) && !program.body.binding_root_clauses.is_empty() {
            self.run_binding_roots(program, source)?;
        }
        if token_plan.has_flat_tokens == Flag::Lowered
            && program.body.file_clauses.is_empty()
            && self.scratch.active_lines.is_empty()
        {
            return Ok(());
        }
        let (root, root_facts) = (self.tree.root(), self.tree.node(self.tree.root()));
        let root_owner = AncestorFrame {
            node: root,
            kind: root_facts.kind,
        };
        if token_plan.has_flat_tokens == Flag::Raised {
            let t_tok = self.prof_now();
            {
                let mut tr = <Owner::TokenRoots as TokenRootsServicePort>::Session::from((
                    self.owner.token_roots(),
                    &mut self.scratch.token_roots,
                    self.tree,
                ));
                TokenRootsSessionServicePort::eval_flat(
                    &mut tr,
                    self.owner.screener().active_view(&self.scratch.screener),
                    FlatTokenInput {
                        program,
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        selection: token_plan.flat_selection,
                    },
                    &mut self.scratch.token_hits,
                )?;
            }
            self.state.clear_extra_anc();
            for idx in 0..self.scratch.token_hits.0.len() {
                let (Some(&hit), Some(clause)) = (
                    self.scratch.token_hits.0.get(idx),
                    self.scratch
                        .token_hits
                        .0
                        .get(idx)
                        .and_then(|h| program.body.clauses.get(h.cid.0)),
                ) else {
                    continue;
                };
                let kidx = Count(usize::from(u16::from(hit.token.kind)));
                self.input.on_clause_start(kidx, clause.rule, hit.cid);
                let (before, tm) = (self.state.pass_headers.len(), self.prof_now());
                let mut h = self.state.take_pass_hits();
                let mut step = NodeStep {
                    source,
                    base_ancestors: &[],
                    base_anc_counts: &[],
                    extra_ancestors: &mut self.state.extra_anc,
                    line_starts: &mut self.scratch.line_starts,
                    line_tokens: &[],
                };
                let res = self.matcher.match_token_root(
                    &mut VmMatchTarget {
                        step: &mut step,
                        hits: &mut h,
                    },
                    hit.cid,
                    TokenRootAnchor {
                        owner: root_owner,
                        token: hit.token,
                        field_index: hit.field_index,
                    },
                    clause,
                );
                self.state.put_pass_hits(h);
                res?;
                self.input.record_clause_end(
                    tm,
                    self.prof_now(),
                    kidx,
                    clause.rule,
                    hit.cid,
                    Count(self.state.pass_headers.len().saturating_sub(before)),
                );
                if !self
                    .scratch
                    .token_hits
                    .0
                    .get(idx + 1)
                    .is_some_and(|n| n.token.span == hit.token.span)
                    && self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD
                {
                    let mut chunk = self.state.take_pass_hits();
                    let flush_res = (self.on_chunk)(&mut chunk);
                    local_helpers::clear_matched_hits_bounded(
                        &mut chunk,
                        Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                        Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                        Count(HIT_SLAB_FLUSH_ANC_CAP),
                    );
                    self.state.put_pass_hits(chunk);
                    flush_res?;
                }
            }
            self.input.on_tokens_end(t_tok, self.prof_now());
        }
        if !program.body.file_clauses.is_empty() {
            self.matcher.begin_node(root, RootTokenCache::Direct);
            for &cid in &program.body.file_clauses {
                let active = self.owner.screener().active_view(&self.scratch.screener);
                if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Raised
                    && let Some(clause) = program.body.clauses.get(cid.0)
                {
                    let mut h = self.state.take_pass_hits();
                    let mut step = NodeStep {
                        source,
                        base_ancestors: &[],
                        base_anc_counts: &[],
                        extra_ancestors: &mut self.state.extra_anc,
                        line_starts: &mut self.scratch.line_starts,
                        line_tokens: &[],
                    };
                    let res = self.matcher.match_root(
                        &mut VmMatchTarget {
                            step: &mut step,
                            hits: &mut h,
                        },
                        cid,
                        root,
                        root_facts,
                        clause,
                    );
                    self.state.put_pass_hits(h);
                    res?;
                    if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
                        let mut chunk = self.state.take_pass_hits();
                        let flush_res = (self.on_chunk)(&mut chunk);
                        local_helpers::clear_matched_hits_bounded(
                            &mut chunk,
                            Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                            Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                            Count(HIT_SLAB_FLUSH_ANC_CAP),
                        );
                        self.state.put_pass_hits(chunk);
                        flush_res?;
                    }
                }
            }
        }
        if !self.scratch.active_lines.is_empty() {
            post_walk::prepare_line_tokens_and_spatial(self.scratch, program, source)?;
            let active = self.owner.screener().active_view(&self.scratch.screener);
            self.scratch.line_live.fill(active.admitted_bits, program);
            let (mut line_i, line_total) = (0_usize, self.scratch.line_tokens.len());
            while line_i < line_total
                || self.scratch.pending_cursor.0 < self.scratch.pending_lines.len()
            {
                if let Some(&item) = self
                    .scratch
                    .pending_lines
                    .get(self.scratch.pending_cursor.0)
                {
                    self.scratch.pending_cursor.0 += 1;
                    if let Some(clause) = program.body.clauses.get(item.cid.0) {
                        let line_tokens = mem::take(&mut self.scratch.line_tokens);
                        let mut h = self.state.take_pass_hits();
                        let mut step = NodeStep {
                            source,
                            base_ancestors: &[],
                            base_anc_counts: &[],
                            extra_ancestors: &mut self.state.extra_anc,
                            line_starts: &mut self.scratch.line_starts,
                            line_tokens: &line_tokens,
                        };
                        let res = self.matcher.match_token_root(
                            &mut VmMatchTarget {
                                step: &mut step,
                                hits: &mut h,
                            },
                            item.cid,
                            TokenRootAnchor {
                                owner: root_owner,
                                token: item.token,
                                field_index: item.field_index,
                            },
                            clause,
                        );
                        self.state.put_pass_hits(h);
                        self.scratch.line_tokens = line_tokens;
                        res?;
                    }
                    continue;
                }
                if self.state.pass_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
                    let mut chunk = self.state.take_pass_hits();
                    let flush_res = (self.on_chunk)(&mut chunk);
                    local_helpers::clear_matched_hits_bounded(
                        &mut chunk,
                        Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                        Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                        Count(HIT_SLAB_FLUSH_ANC_CAP),
                    );
                    self.state.put_pass_hits(chunk);
                    flush_res?;
                }
                self.collect_ast_line_candidates(program, source, WalkLineIndex(line_i))?;
                line_i += 1;
            }
        }
        Ok(())
    }
}
