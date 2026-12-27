//! Compact lexical-only VM executing the syntax-independent subset of `VmOp`
//! directly over `LexicalFileServicePort` (zero AST nodes).

mod checks;

use super::super::slice_span;
use crate::direct_match::concepts::matcher::local_eval;
use crate::direct_match::concepts::vm_ir::ops::{DescAxisData, VmOp};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, JoinAffix, SlotTarget,
};
use crate::direct_match::concepts::vm_ir::search::MatchedByteGroup;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::{AncKindsRef, DirectBoundNode};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, CompiledClause, LexicalNoNode, NodeIdentity, SourceBytes,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

/// Lightweight candidate held inside one lexical VM register (zero AST node handle).
#[derive(Clone, Copy)]
pub(super) enum LexCand {
    /// Whole-file virtual span (used for file-root clauses).
    File {
        /// Full byte span of the file.
        span: ByteSpan,
    },
    /// Concrete lexical token (or synthetic line token).
    Token {
        /// Lexical token metadata and byte span.
        token: SyntaxToken,
        /// Zero-based positional ordinal (token or line index).
        fi: Count,
    },
}

impl LexCand {
    /// Source byte span of this candidate.
    #[inline]
    pub(super) const fn span(self) -> ByteSpan {
        match self {
            Self::File { span } => span,
            Self::Token { token, .. } => token.span,
        }
    }

    /// Syntactic kind code (`KindBits(0)` for file root).
    #[inline]
    const fn kind(self) -> KindBits {
        match self {
            Self::File { .. } => KindBits(0),
            Self::Token { token, .. } => token.kind,
        }
    }

    /// Zero-based positional index (`0` for file root).
    #[inline]
    const fn field_index(self) -> Count {
        match self {
            Self::File { .. } => Count(0),
            Self::Token { fi, .. } => fi,
        }
    }

    /// Convert to a `BoundSlot<LexicalNoNode>` for `slot`.
    #[inline]
    const fn into_bound(self, slot: Count) -> BoundSlot<LexicalNoNode> {
        let span = self.span();
        let kind = self.kind();
        let node = match self {
            Self::File { .. } => DirectBoundNode::Leaf,
            Self::Token { token, .. } => DirectBoundNode::Token {
                owner: LexicalNoNode,
                token,
            },
        };
        BoundSlot {
            slot,
            id: NodeIdentity {
                start: span.start,
                end: span.end,
                kind,
            },
            start: span.start,
            end: span.end,
            field_index: self.field_index(),
            node,
            anc_ref: AncKindsRef::None,
        }
    }
}

/// Register slot state inside the lexical VM.
#[derive(Clone, Copy)]
enum LexReg {
    /// Unassigned register.
    Empty,
    /// Assigned lexical candidate.
    Full(LexCand),
}

/// Control flow signal returned by one recursive lexical VM step.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LexFlow {
    /// Continue searching sibling/descendant branches.
    Continue,
    /// Stop searching the enclosing `StreamFirst` / `ProbeExists` scope.
    Stop,
}

/// Outcome of executing one non-branching VM instruction.
enum StepVerdict {
    /// Advance to `pc + 1`.
    Next,
    /// Predicate failed; unwind bindings and continue enclosing search.
    Reject,
}

/// Bundled parameters for branching `CapturePattern::Group` execution.
struct CaptureGroupReq<'a> {
    /// Active clause identifier.
    cid: ClauseId,
    /// Active compiled clause.
    clause: &'a CompiledClause,
    /// Current instruction PC.
    pc: usize,
    /// Target lexical candidate.
    cand: LexCand,
    /// Optional capture slot for the matched group.
    slot: SlotTarget,
}

/// Bundled parameters for lexical `DescendantAxis(Token)` seal helpers.
struct DescTokenReq<'a> {
    /// Active clause identifier.
    cid: ClauseId,
    /// Active compiled clause.
    clause: &'a CompiledClause,
    /// Compiled descendant axis descriptor.
    desc: &'a DescAxisData,
    /// Start PC of the sub-program body.
    sub_pc: usize,
    /// Continuation PC following the descendant axis.
    cont_pc: usize,
}

/// Compact lexical-only VM executing the syntax-independent subset of `VmOp`.
pub(super) struct LexicalVm<'a, 'b, L> {
    /// Borrowed rejected-file lexical port.
    lexical: &'a L,
    /// Full UTF-8 source bytes.
    source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    line_starts: &'b mut Vec<Count>,
    /// Reusable buffer for `lexical.file_tokens` queries inside `DescendantAxis(Token)`.
    token_buf: &'b mut Vec<SyntaxToken>,
    /// Register file for the active clause.
    regs: Vec<LexReg>,
    /// Active capture bindings stack.
    bindings: Vec<BoundSlot<LexicalNoNode>>,
    /// Reusable tuple-set encoding scratch buffer.
    tuple_buf: Vec<u8>,
}

/// Convert `usize` to `u32`, returning `WalkError::Library` on overflow.
#[inline]
fn usize_to_u32(val: usize) -> Result<u32, WalkError> {
    u32::try_from(val).ok().ok_or(WalkError::Library)
}

/// Convert `u32` to `usize`, returning `WalkError::Library` on overflow.
#[inline]
fn u32_to_usize(val: u32) -> Result<usize, WalkError> {
    usize::try_from(val).ok().ok_or(WalkError::Library)
}

/// Apply an integer line-offset `JoinAffix::Add` adjustment when present.
#[inline]
const fn apply_line_affix(line: i64, affix: &JoinAffix) -> i64 {
    match affix {
        JoinAffix::Add(delta) => line.saturating_add(*delta),
        JoinAffix::None | JoinAffix::StripPrefix(_) | JoinAffix::StripSuffix(_) => line,
    }
}

impl<'a, 'b, L: LexicalFileServicePort> LexicalVm<'a, 'b, L> {
    /// Construct a fresh lexical VM borrowing scratch buffers from `WalkPassScratch`.
    pub(super) fn new(
        lexical: &'a L,
        source: SourceBytes<'a>,
        line_starts: &'b mut Vec<Count>,
        token_buf: &'b mut Vec<SyntaxToken>,
    ) -> Self {
        Self {
            lexical,
            source,
            line_starts,
            token_buf,
            regs: Vec::with_capacity(8),
            bindings: Vec::with_capacity(8),
            tuple_buf: Vec::new(),
        }
    }

    /// Execute `clause.vm` anchored at `root` and append surviving hits into `hits`.
    pub(super) fn run_clause(
        &mut self,
        cid: ClauseId,
        clause: &CompiledClause,
        root: LexCand,
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<(), WalkError> {
        self.regs.clear();
        self.set_reg(0, root);
        self.bindings.clear();
        match self.exec_ops(cid, clause, 0, hits)? {
            LexFlow::Continue | LexFlow::Stop => Ok(()),
        }
    }

    /// Assign candidate `cand` into register `reg`, growing `self.regs` lazily as needed.
    #[inline]
    fn set_reg(&mut self, reg: u8, cand: LexCand) {
        let idx = usize::from(reg);
        if idx >= self.regs.len() {
            self.regs.resize(idx + 1, LexReg::Empty);
        }
        if let Some(slot) = self.regs.get_mut(idx) {
            *slot = LexReg::Full(cand);
        }
    }

    /// Read assigned candidate from register `reg`.
    #[inline]
    fn reg(&self, reg: u8) -> Result<LexCand, WalkError> {
        match self.regs.get(usize::from(reg)) {
            Some(LexReg::Full(cand)) => Ok(*cand),
            Some(LexReg::Empty) | None => Err(WalkError::Library),
        }
    }

    /// Compute 1-based physical line number of byte offset `off`.
    #[inline]
    fn line_of(&mut self, off: Offset) -> Count {
        let starts = local_eval::ensure_line_starts(self.source, self.line_starts);
        let byte_pos = usize::try_from(off.0).unwrap_or(usize::MAX);
        Count(starts.partition_point(|&start| start.0 <= byte_pos))
    }

    /// Execute a lexical `DescendantAxis(Token)` instruction over `lexical.file_tokens`.
    fn exec_desc_tokens(
        &mut self,
        cid: ClauseId,
        clause: &CompiledClause,
        pc: usize,
        desc: &DescAxisData,
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        if desc.element != MatchElement::Token {
            return Err(WalkError::Library);
        }
        let src_cand = self.reg(desc.src)?;
        let parent_span = src_cand.span();
        let selection = TokenSelection::from(&desc.tok_scope);
        let mut local_toks = Vec::new();
        self.token_buf.clear();
        self.lexical.file_tokens(selection, self.token_buf);
        for &tok in self.token_buf.iter() {
            if tok.span.start >= parent_span.start
                && tok.span.end <= parent_span.end
                && local_eval::kind_filter_matches(&desc.kinds, tok.kind) == Flag::Raised
            {
                local_toks.push(tok);
            }
        }
        let req = DescTokenReq {
            cid,
            clause,
            desc,
            sub_pc: pc + 1,
            cont_pc: pc + usize::from(desc.sub_len),
        };
        match desc.exec {
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => self.exec_desc_probe(&req, &local_toks, hits),
            AxisExec::StreamExists | AxisExec::StreamFirst => {
                self.exec_desc_stream(&req, &local_toks, hits)
            }
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                self.exec_desc_collect(&req, &local_toks, hits)
            }
        }
    }

    /// Execute probe-mode (`Exists`/`Absent`/`Count`/`MoreThan`) lexical descendant token seals.
    fn exec_desc_probe(
        &mut self,
        req: &DescTokenReq<'_>,
        local_toks: &[SyntaxToken],
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        match req.desc.exec {
            AxisExec::ProbeExists => {
                for (idx, &tok) in local_toks.iter().enumerate() {
                    if self.probe_sub(req, tok, Count(idx))? == Flag::Raised {
                        return self.exec_ops(req.cid, req.clause, req.cont_pc, hits);
                    }
                }
                Ok(LexFlow::Continue)
            }
            AxisExec::ProbeAbsent => {
                for (idx, &tok) in local_toks.iter().enumerate() {
                    if self.probe_sub(req, tok, Count(idx))? == Flag::Raised {
                        return Ok(LexFlow::Continue);
                    }
                }
                self.exec_ops(req.cid, req.clause, req.cont_pc, hits)
            }
            AxisExec::ProbeCount(expected) => {
                let mut count = 0_u32;
                for (idx, &tok) in local_toks.iter().enumerate() {
                    if self.probe_sub(req, tok, Count(idx))? == Flag::Raised {
                        count = count.saturating_add(1);
                    }
                }
                if count == expected {
                    self.exec_ops(req.cid, req.clause, req.cont_pc, hits)
                } else {
                    Ok(LexFlow::Continue)
                }
            }
            AxisExec::ProbeMoreThan(min_count) => {
                let mut count = 0_u32;
                for (idx, &tok) in local_toks.iter().enumerate() {
                    if self.probe_sub(req, tok, Count(idx))? == Flag::Raised {
                        count = count.saturating_add(1);
                        if count > min_count {
                            return self.exec_ops(req.cid, req.clause, req.cont_pc, hits);
                        }
                    }
                }
                Ok(LexFlow::Continue)
            }
            AxisExec::StreamExists
            | AxisExec::StreamFirst
            | AxisExec::CollectLast
            | AxisExec::CollectCount(_)
            | AxisExec::CollectMoreThan(_) => Err(WalkError::Library),
        }
    }

    /// Execute stream-mode (`StreamExists`/`StreamFirst`) lexical descendant token seals.
    fn exec_desc_stream(
        &mut self,
        req: &DescTokenReq<'_>,
        local_toks: &[SyntaxToken],
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        let first_only = req.desc.exec == AxisExec::StreamFirst;
        for (idx, &tok) in local_toks.iter().enumerate() {
            let saved = self.bindings.len();
            self.set_reg(
                req.desc.dst,
                LexCand::Token {
                    token: tok,
                    fi: Count(idx),
                },
            );
            let mut sub_hits = HitSlab::new();
            let sub_flow = self.exec_ops(req.cid, req.clause, req.sub_pc, &mut sub_hits)?;
            if !first_only && sub_flow == LexFlow::Stop && sub_hits.is_empty() == Flag::Raised {
                self.bindings.truncate(saved);
                return Ok(LexFlow::Stop);
            }
            if sub_hits.is_empty() == Flag::Lowered {
                for &hdr in sub_hits.headers() {
                    let bnds = sub_hits.bindings_of(hdr)?;
                    self.bindings.truncate(saved);
                    self.bindings.extend_from_slice(bnds);
                    let flow = self.exec_ops(req.cid, req.clause, req.cont_pc, hits)?;
                    if first_only || flow == LexFlow::Stop {
                        self.bindings.truncate(saved);
                        return Ok(flow);
                    }
                }
            }
            self.bindings.truncate(saved);
        }
        Ok(LexFlow::Continue)
    }

    /// Execute collector-mode (`CollectLast`/`CollectCount`/`CollectMoreThan`) lexical descendant token seals.
    fn exec_desc_collect(
        &mut self,
        req: &DescTokenReq<'_>,
        local_toks: &[SyntaxToken],
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        let mut witnesses: Vec<Vec<BoundSlot<LexicalNoNode>>> = Vec::new();
        for (idx, &tok) in local_toks.iter().enumerate() {
            let saved = self.bindings.len();
            self.set_reg(
                req.desc.dst,
                LexCand::Token {
                    token: tok,
                    fi: Count(idx),
                },
            );
            let mut sub_hits = HitSlab::new();
            match self.exec_ops(req.cid, req.clause, req.sub_pc, &mut sub_hits)? {
                LexFlow::Continue | LexFlow::Stop => {}
            }
            for &hdr in sub_hits.headers() {
                witnesses.push(sub_hits.bindings_of(hdr)?.to_vec());
            }
            self.bindings.truncate(saved);
        }
        let matched_len = u32::try_from(witnesses.len()).unwrap_or(u32::MAX);
        let run_all = match req.desc.exec {
            AxisExec::CollectLast => {
                if let Some(last) = witnesses.pop() {
                    let saved = self.bindings.len();
                    self.bindings.extend_from_slice(&last);
                    let flow = self.exec_ops(req.cid, req.clause, req.cont_pc, hits)?;
                    self.bindings.truncate(saved);
                    return Ok(flow);
                }
                false
            }
            AxisExec::CollectCount(expected) => matched_len == expected,
            AxisExec::CollectMoreThan(min_count) => matched_len > min_count,
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst => false,
        };
        if run_all {
            let saved = self.bindings.len();
            for witness in witnesses {
                self.bindings.truncate(saved);
                self.bindings.extend_from_slice(&witness);
                if self.exec_ops(req.cid, req.clause, req.cont_pc, hits)? == LexFlow::Stop {
                    self.bindings.truncate(saved);
                    return Ok(LexFlow::Stop);
                }
            }
            self.bindings.truncate(saved);
        }
        Ok(LexFlow::Continue)
    }

    /// Run a sub-program starting at `req.sub_pc` for one candidate token and report whether it hit `EndSub`.
    fn probe_sub(
        &mut self,
        req: &DescTokenReq<'_>,
        tok: SyntaxToken,
        fi: Count,
    ) -> Result<Flag, WalkError> {
        let saved = self.bindings.len();
        self.set_reg(req.desc.dst, LexCand::Token { token: tok, fi });
        let mut sub_hits = HitSlab::new();
        match self.exec_ops(req.cid, req.clause, req.sub_pc, &mut sub_hits)? {
            LexFlow::Continue | LexFlow::Stop => {}
        }
        self.bindings.truncate(saved);
        Ok(if sub_hits.is_empty() == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        })
    }

    /// Evaluate a `CapturePattern::Group` branching capture instruction.
    fn exec_capture_group(
        &mut self,
        req: &CaptureGroupReq<'_>,
        regex: &crate::direct_match::concepts::vm_ir::search::CompiledByteRegex,
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        let span = req.cand.span();
        let bytes = slice_span(self.source, span)?;
        let before = self.bindings.len();
        for matched in regex.primary_captures_iter(bytes.0) {
            let MatchedByteGroup::Matched {
                start: group_start,
                end: group_end,
                ..
            } = matched
            else {
                continue;
            };
            if let SlotTarget::Slot(slot_idx) = req.slot {
                let base = u32_to_usize(span.start.0)?;
                let g_lo = usize_to_u32(base + group_start)?;
                let g_hi = usize_to_u32(base + group_end)?;
                self.bindings.truncate(before);
                self.bindings.push(BoundSlot {
                    slot: slot_idx,
                    id: NodeIdentity {
                        start: Offset(g_lo),
                        end: Offset(g_hi),
                        kind: req.cand.kind(),
                    },
                    start: Offset(g_lo),
                    end: Offset(g_hi),
                    field_index: req.cand.field_index(),
                    node: DirectBoundNode::Leaf,
                    anc_ref: AncKindsRef::None,
                });
            }
            if self.exec_ops(req.cid, req.clause, req.pc + 1, hits)? == LexFlow::Stop {
                self.bindings.truncate(before);
                return Ok(LexFlow::Stop);
            }
        }
        self.bindings.truncate(before);
        Ok(LexFlow::Continue)
    }

    /// Evaluate a single linear (non-branching) predicate or capture instruction.
    fn eval_linear_op(
        &mut self,
        clause: &CompiledClause,
        op: &VmOp,
    ) -> Result<StepVerdict, WalkError> {
        match op {
            VmOp::CaptureWhole { reg, slot } => {
                let cand = self.reg(*reg)?;
                self.bindings.push(cand.into_bound(*slot));
                Ok(StepVerdict::Next)
            }
            VmOp::CheckPrefix { reg, prefix } => {
                let bytes = slice_span(self.source, self.reg(*reg)?.span())?;
                Ok(if bytes.0.starts_with(prefix.as_ref()) {
                    StepVerdict::Next
                } else {
                    StepVerdict::Reject
                })
            }
            VmOp::ExcludePrefix { reg, prefix } => {
                let bytes = slice_span(self.source, self.reg(*reg)?.span())?;
                Ok(if bytes.0.starts_with(prefix.as_ref()) {
                    StepVerdict::Reject
                } else {
                    StepVerdict::Next
                })
            }
            VmOp::CheckSource { reg, data } => {
                checks::eval_check_source(self.source, self.reg(*reg)?.span(), data)
            }
            VmOp::CheckLine {
                reg,
                line_head,
                exact,
            } => checks::eval_check_line(self, *reg, *line_head, *exact),
            VmOp::CheckRegex { reg, data } => {
                checks::eval_check_regex(self.source, self.reg(*reg)?.span(), data)
            }
            VmOp::CheckFactNum {
                reg,
                prop,
                op: cmp,
                expected,
            } => checks::eval_check_fact_num(self.lexical, self.reg(*reg)?, *prop, *cmp, *expected),
            VmOp::CheckFactBytes {
                reg,
                prop,
                op: cmp,
                expected,
            } => checks::eval_check_fact_bytes(
                self.lexical,
                self.reg(*reg)?,
                *prop,
                *cmp,
                expected.as_ref(),
            ),
            VmOp::CheckFact { reg, test } => {
                checks::eval_check_fact(self.lexical, self.reg(*reg)?, test)
            }
            VmOp::CheckFactOr { reg, tests } => {
                checks::eval_check_fact_or(self.lexical, self.reg(*reg)?, tests)
            }
            VmOp::CheckJoin { self_reg, join_idx } => {
                let cand = self.reg(*self_reg)?;
                let test = clause
                    .vm
                    .joins
                    .get(usize::from(*join_idx))
                    .ok_or(WalkError::Library)?;
                Ok(if checks::eval_join(self, cand, test)? == Flag::Raised {
                    StepVerdict::Next
                } else {
                    StepVerdict::Reject
                })
            }
            VmOp::CheckTupleSet(check) => {
                Ok(if checks::eval_tuple_set(self, check)? == Flag::Raised {
                    StepVerdict::Next
                } else {
                    StepVerdict::Reject
                })
            }
            VmOp::CapturePattern { .. }
            | VmOp::DescendantAxis(_)
            | VmOp::EndSub
            | VmOp::Emit
            | VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::ChildAxis(_)
            | VmOp::SiblingAxis(_) => Err(WalkError::Library),
        }
    }

    /// Execute compiled bytecode starting at `start_pc`.
    fn exec_ops(
        &mut self,
        cid: ClauseId,
        clause: &CompiledClause,
        start_pc: usize,
        hits: &mut HitSlab<LexicalNoNode>,
    ) -> Result<LexFlow, WalkError> {
        let saved_bindings = self.bindings.len();
        let mut pc = start_pc;
        while let Some(op) = clause.vm.ops.get(pc) {
            match op {
                VmOp::CapturePattern { reg, slot, pattern } => {
                    let cand = self.reg(*reg)?;
                    match &**pattern {
                        CapturePattern::Whole => {
                            if let SlotTarget::Slot(slot_idx) = *slot {
                                self.bindings.push(cand.into_bound(slot_idx));
                            }
                            pc += 1;
                        }
                        CapturePattern::Group(regex) => {
                            let req = CaptureGroupReq {
                                cid,
                                clause,
                                pc,
                                cand,
                                slot: *slot,
                            };
                            let flow = self.exec_capture_group(&req, regex, hits)?;
                            self.bindings.truncate(saved_bindings);
                            return Ok(flow);
                        }
                    }
                }
                VmOp::DescendantAxis(desc) => {
                    let flow = self.exec_desc_tokens(cid, clause, pc, desc, hits)?;
                    self.bindings.truncate(saved_bindings);
                    return Ok(flow);
                }
                VmOp::EndSub | VmOp::Emit => {
                    hits.push_from_pool(cid, &self.bindings, &[])?;
                    self.bindings.truncate(saved_bindings);
                    return Ok(LexFlow::Continue);
                }
                VmOp::CaptureWhole { .. }
                | VmOp::CheckPrefix { .. }
                | VmOp::ExcludePrefix { .. }
                | VmOp::CheckSource { .. }
                | VmOp::CheckLine { .. }
                | VmOp::CheckRegex { .. }
                | VmOp::CheckFactNum { .. }
                | VmOp::CheckFactBytes { .. }
                | VmOp::CheckFact { .. }
                | VmOp::CheckFactOr { .. }
                | VmOp::CheckJoin { .. }
                | VmOp::CheckTupleSet(_) => match self.eval_linear_op(clause, op)? {
                    StepVerdict::Next => pc += 1,
                    StepVerdict::Reject => {
                        self.bindings.truncate(saved_bindings);
                        return Ok(LexFlow::Continue);
                    }
                },
                VmOp::FieldNode { .. }
                | VmOp::FieldNodeMulti(_)
                | VmOp::ParentNode { .. }
                | VmOp::ParentNodeMulti(_)
                | VmOp::NearestNode(_)
                | VmOp::AncestorNode(_)
                | VmOp::SemanticEdge(_)
                | VmOp::CheckFieldIndex { .. }
                | VmOp::CheckTag { .. }
                | VmOp::CheckOp { .. }
                | VmOp::ChildAxis(_)
                | VmOp::SiblingAxis(_) => {
                    self.bindings.truncate(saved_bindings);
                    return Err(WalkError::Library);
                }
            }
        }
        self.bindings.truncate(saved_bindings);
        Ok(LexFlow::Continue)
    }
}
