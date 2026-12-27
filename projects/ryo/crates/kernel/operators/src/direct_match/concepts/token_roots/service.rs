//! Profiled `TokenRootsServicePort` implementation.

mod gate;

use self::gate::admit_token_gate;
use super::interface::{
    FlatChunkRange, FlatTokenInput, TokenRootHit, TokenRootInput, TokenRootsScratch,
    TokenRootsServicePort, TokenRootsSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::fused::{
    LiveChunkList, OwnerKindQuery, dispatch_fused_bucket, resolve_bucket_line_query,
};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::internal::{TokenRootMeta, TokenRootPresence};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken};
use ryo_language::{ByteSpan, Count, Flag, KindBits};

/// Maximum retained capacity of `scratch_tokens` across files on a worker (32K tokens = 512 KB).
const SCRATCH_TOKENS_RETAIN_CAP: usize = 32_768;
/// Maximum retained capacity of flat live-chunk scratch buffers across files on a worker.
const FLAT_CHUNKS_RETAIN_CAP: usize = 256;

/// Slice a byte span out of `src`, returning `WalkError::Library` if out of bounds.
#[inline]
fn slice_span(src: SourceBytes<'_>, span: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let Ok(lo) = usize::try_from(span.start.0) else {
        return Err(WalkError::Library);
    };
    let Ok(hi) = usize::try_from(span.end.0) else {
        return Err(WalkError::Library);
    };
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

/// Test whether sorted `spans` contains exact `target` byte span in O(log S).
#[inline]
fn exact_tok_span_present(spans: &[ByteSpan], target: ByteSpan) -> Flag {
    let idx =
        spans.partition_point(|span| (span.start.0, span.end.0) < (target.start.0, target.end.0));
    if spans.get(idx) == Some(&target) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test in O(1) whether two 1,024-bit `KindMask` values share at least one raised kind bit.
#[inline]
fn kind_masks_overlap(lhs: &KindMask, rhs: &KindMask) -> Flag {
    let mut acc = 0_u64;
    for (left, right) in lhs.as_ref().iter().zip(rhs.as_ref()) {
        acc |= *left & *right;
    }
    if acc != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether a token-root clause's owner and precomputed ancestor-kind mask requirements hold.
#[inline]
fn token_owner_context_matches(
    meta: &TokenRootMeta,
    owner_kind: KindBits,
    proper_anc_mask: &KindMask,
) -> Flag {
    if meta.has_owner_kinds == Flag::Raised && meta.owner_kinds[owner_kind] == Flag::Lowered {
        return Flag::Lowered;
    }
    if meta.has_req_anc == Flag::Raised
        && meta.req_anc_kinds[owner_kind] == Flag::Lowered
        && kind_masks_overlap(proper_anc_mask, &meta.req_anc_kinds) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if meta.has_req_proper_anc == Flag::Raised
        && kind_masks_overlap(proper_anc_mask, &meta.req_proper_anc_kinds) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Borrowed admission view used for bounded fused-chunk liveness checks (`<= 16` clauses/chunk).
#[derive(Clone, Copy)]
struct AdmittedClauses<'a>(&'a [Flag]);

impl AdmittedClauses<'_> {
    /// Return `Flag::Raised` iff any clause in `clauses` is admitted.
    #[inline]
    fn any_live(self, clauses: &[ClauseId]) -> Flag {
        for cid in clauses {
            if self.0.get(cid.0) == Some(&Flag::Raised) {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Reset reusable `eval_flat` live-chunk scratch on `scratch` while capping retained capacities.
fn reset_flat_scratch(scratch: &mut TokenRootsScratch, kind_count: usize) {
    for &tk in &scratch.touched_kinds {
        if let Some(entry) = scratch.kind_range.get_mut(tk) {
            *entry = FlatChunkRange::unscanned();
        }
    }
    scratch.touched_kinds.clear();
    if scratch.touched_kinds.capacity() > FLAT_CHUNKS_RETAIN_CAP {
        scratch.touched_kinds.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
    }
    scratch.live_chunks.clear();
    if scratch.live_chunks.capacity() > FLAT_CHUNKS_RETAIN_CAP {
        scratch.live_chunks.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
    }
    scratch.live_any_chunks.clear();
    if scratch.live_any_chunks.capacity() > FLAT_CHUNKS_RETAIN_CAP {
        scratch.live_any_chunks.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
    }
    if scratch.kind_range.len() < kind_count {
        scratch
            .kind_range
            .resize(kind_count, FlatChunkRange::unscanned());
    }
}

/// Populate `live_any_chunks` on `scratch` for `bucket` under `active`.
fn populate_any_chunks(
    scratch: &mut TokenRootsScratch,
    bucket: &FusedBucket,
    active: ActiveScreenView<'_>,
) {
    let admitted = AdmittedClauses(active.admitted);
    for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
        if admitted.any_live(&chunk.clauses) == Flag::Raised {
            scratch.live_any_chunks.push(ci);
        }
    }
}

/// Lazily populate and return the cached live regex chunk indices for token kind `tk`.
#[inline]
fn live_chunks_for_kind<'a>(
    scratch: &'a mut TokenRootsScratch,
    tk: usize,
    bucket: &FusedBucket,
    active: ActiveScreenView<'_>,
) -> &'a [usize] {
    let range = if let Some(entry) = scratch.kind_range.get(tk).copied()
        && entry.scanned == Flag::Raised
    {
        entry
    } else {
        let start = scratch.live_chunks.len();
        let admitted = AdmittedClauses(active.admitted);
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if admitted.any_live(&chunk.clauses) == Flag::Raised {
                scratch.live_chunks.push(ci);
            }
        }
        let computed = FlatChunkRange {
            scanned: Flag::Raised,
            start: u32::try_from(start).unwrap_or(0),
            len: u16::try_from(scratch.live_chunks.len().saturating_sub(start)).unwrap_or(0),
        };
        if let Some(slot) = scratch.kind_range.get_mut(tk) {
            *slot = computed;
            scratch.touched_kinds.push(tk);
        }
        computed
    };
    if range.len == 0 {
        return &[];
    }
    let lo = usize::try_from(range.start).unwrap_or(0);
    let hi = lo + usize::from(range.len);
    match scratch.live_chunks.get(lo..hi) {
        Some(slice) => slice,
        None => &[],
    }
}

/// Stateless token-root evaluator retaining only instrumentation.
pub(super) struct TokenRootsService<I> {
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<I: Instruments> TokenRootsService<I> {
    /// Construct a new stateless token-roots service bound to `instruments`.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Evaluate flat token-root clauses across already-collected `scratch.scratch_tokens`.
    fn run_flat_tokens(
        scratch: &mut TokenRootsScratch,
        active: ActiveScreenView<'_>,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        line_starts: &mut Vec<Count>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError> {
        if scratch.scratch_tokens.is_empty() {
            return Ok(());
        }
        let kind_count = program.body.flat_token_dispatch.len();
        reset_flat_scratch(scratch, kind_count);
        populate_any_chunks(scratch, &program.body.flat_any_token_dispatch, active);
        let tokens = std::mem::take(&mut scratch.scratch_tokens);
        let mut runner = FlatTokenRunner {
            active,
            program,
            source,
            line_starts,
            scratch,
            out,
        };
        let mut res = Ok(());
        for &tok in &tokens {
            match slice_span(source, tok.span) {
                Ok(tbytes) => {
                    if let Err(err) = runner.eval_token(tok, tbytes) {
                        res = Err(err);
                        break;
                    }
                }
                Err(err) => {
                    res = Err(err);
                    break;
                }
            }
        }
        scratch.scratch_tokens = tokens;
        res
    }
}

impl<I: Instruments> TokenRootsServicePort for TokenRootsService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TokenRootsReader<'a, Self, T>
    where
        Self: 'a;

    fn new_scratch(&self) -> TokenRootsScratch {
        TokenRootsScratch::empty()
    }

    fn reset_file(&self, scratch: &mut TokenRootsScratch) {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                scratch.scratch_tokens.clear();
                if scratch.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    scratch.scratch_tokens.shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                reset_flat_scratch(scratch, 0);
            });
    }

    fn eval_flat_lexical<L>(
        &self,
        scratch: &mut TokenRootsScratch,
        lexical: &L,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError>
    where
        L: LexicalFileServicePort,
    {
        let FlatTokenInput {
            program,
            source,
            line_starts,
            selection,
        } = input;
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.clear();
                scratch.scratch_tokens.clear();
                if scratch.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    scratch.scratch_tokens.shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                lexical.file_tokens(selection, &mut scratch.scratch_tokens);
                Self::run_flat_tokens(scratch, active, program, source, line_starts, out)
            })
    }
}

/// Per-file token-root reader borrowing the stateless service, worker scratch, and one live syntax tree.
pub(super) struct TokenRootsReader<'a, Owner, T> {
    /// Immutable borrow of the owning token-roots service.
    owner: &'a Owner,
    /// Reusable per-worker scratch buffers.
    scratch: &'a mut TokenRootsScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> TokenRootsReader<'a, Owner, T> {
    /// Bind a token-roots service, worker scratch, and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut TokenRootsScratch, tree: &'a T) -> Self {
        Self {
            owner,
            scratch,
            tree,
        }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a mut TokenRootsScratch, &'a T)>
    for TokenRootsReader<'a, Owner, T>
{
    #[inline]
    fn from((owner, scratch, tree): (&'a Owner, &'a mut TokenRootsScratch, &'a T)) -> Self {
        Self::with(owner, scratch, tree)
    }
}

/// Closed outcome of evaluating one candidate token-root clause against its fast gate.
#[derive(Clone, Copy)]
enum AdmittedTokenHit {
    /// Candidate clause was rejected by admission, owner-context, or fast-gate checks.
    Skip,
    /// Candidate clause passed and produced a token-root hit.
    Hit(TokenRootHit),
}

/// Borrowed context for evaluating one AST-owned candidate token inside `eval_node`.
struct NodeTokenEvalCtx<'a> {
    /// Active screen view for the current file.
    active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Full file source bytes.
    source: SourceBytes<'a>,
    /// Owning AST node kind.
    owner_kind: KindBits,
    /// Precomputed bitmask of proper AST ancestor kinds enclosing the owning node.
    proper_anc_mask: KindMask,
    /// Raised when an earlier token on the owning node had the same kind as `tok`.
    has_prior_same_kind: Flag,
    /// Zero-based index of `tok` within the owning node's token list.
    ti: usize,
    /// Token currently under evaluation.
    tok: SyntaxToken,
    /// Raw bytes of `tok`.
    tbytes: SourceBytes<'a>,
}

impl NodeTokenEvalCtx<'_> {
    /// Evaluate one candidate AST-owned token-root clause on `self`, returning a hit if admitted.
    #[inline]
    fn evaluate_clause(&self, cid: ClauseId) -> AdmittedTokenHit {
        if self.active.admitted.get(cid.0) != Some(&Flag::Raised) {
            return AdmittedTokenHit::Skip;
        }
        if let Some(clause) = self.program.body.clauses.get(cid.0)
            && let TokenRootPresence::Token(meta) = &clause.token_root
        {
            if meta.flat_scope == Flag::Raised
                || token_owner_context_matches(meta, self.owner_kind, &self.proper_anc_mask)
                    == Flag::Lowered
            {
                return AdmittedTokenHit::Skip;
            }
            if meta.require_prior_same_kind == Flag::Raised
                && self.has_prior_same_kind == Flag::Lowered
            {
                return AdmittedTokenHit::Skip;
            }
        }
        let Some(&gate) = self.program.body.fast_gates.get(cid.0) else {
            return AdmittedTokenHit::Skip;
        };
        if admit_token_gate(self.program, cid, gate, self.tok, self.source, self.tbytes)
            == Flag::Lowered
        {
            return AdmittedTokenHit::Skip;
        }
        AdmittedTokenHit::Hit(TokenRootHit {
            cid,
            token: self.tok,
            field_index: Count(self.ti),
        })
    }
}

/// Context shared when evaluating flat-scope token buckets for a single token.
struct FlatEvalCtx<'a> {
    /// Active screen view for the current file.
    active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Full source bytes of the file.
    source: SourceBytes<'a>,
    /// Current token under evaluation.
    tok: SyntaxToken,
    /// Token source byte slice.
    tbytes: SourceBytes<'a>,
}

impl FlatEvalCtx<'_> {
    /// Evaluate one flat-scope clause against `self`, returning a hit if admitted.
    #[inline]
    fn evaluate_clause(&self, cid: ClauseId) -> AdmittedTokenHit {
        if self.active.admitted.get(cid.0) != Some(&Flag::Raised) {
            return AdmittedTokenHit::Skip;
        }
        let Some(&gate) = self.program.body.fast_gates.get(cid.0) else {
            return AdmittedTokenHit::Skip;
        };
        if admit_token_gate(self.program, cid, gate, self.tok, self.source, self.tbytes)
            == Flag::Lowered
        {
            return AdmittedTokenHit::Skip;
        }
        AdmittedTokenHit::Hit(TokenRootHit {
            cid,
            token: self.tok,
            field_index: Count(0),
        })
    }
}

/// Co-mutated evaluator state for dispatching a file's flat token stream.
struct FlatTokenRunner<'a> {
    /// Active screen view for the current file.
    active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Full source bytes of the file.
    source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    line_starts: &'a mut Vec<Count>,
    /// Reusable flat live-chunk scratch.
    scratch: &'a mut TokenRootsScratch,
    /// Destination hit buffer.
    out: &'a mut Vec<TokenRootHit>,
}

impl FlatTokenRunner<'_> {
    /// Dispatch one flat-scope token against its kind-indexed and wildcard fused buckets.
    #[inline]
    fn eval_token(&mut self, tok: SyntaxToken, tbytes: SourceBytes<'_>) -> Result<(), WalkError> {
        let ctx = FlatEvalCtx {
            active: self.active,
            program: self.program,
            source: self.source,
            tok,
            tbytes,
        };
        let tk = usize::from(u16::from(tok.kind));
        if let Some(bucket) = self.program.body.flat_token_dispatch.get(tk)
            && bucket.is_empty() == Flag::Lowered
        {
            let live_idxs = live_chunks_for_kind(self.scratch, tk, bucket, self.active);
            let line_query =
                resolve_bucket_line_query(bucket, self.source.0, tok.span.start, self.line_starts);
            let out = &mut *self.out;
            dispatch_fused_bucket(
                bucket,
                LiveChunkList::Precomputed(live_idxs),
                tbytes.0,
                line_query,
                OwnerKindQuery::None,
                |cid| {
                    if let AdmittedTokenHit::Hit(hit) = ctx.evaluate_clause(cid) {
                        out.push(hit);
                    }
                    Ok::<(), WalkError>(())
                },
            )?;
        }
        if self.program.body.flat_any_token_dispatch.is_empty() == Flag::Lowered {
            let line_query = resolve_bucket_line_query(
                &self.program.body.flat_any_token_dispatch,
                self.source.0,
                tok.span.start,
                self.line_starts,
            );
            let out = &mut *self.out;
            dispatch_fused_bucket(
                &self.program.body.flat_any_token_dispatch,
                LiveChunkList::Precomputed(&self.scratch.live_any_chunks),
                tbytes.0,
                line_query,
                OwnerKindQuery::None,
                |cid| {
                    if let AdmittedTokenHit::Hit(hit) = ctx.evaluate_clause(cid) {
                        out.push(hit);
                    }
                    Ok::<(), WalkError>(())
                },
            )?;
        }
        Ok(())
    }
}

impl<I: Instruments, T: SyntaxTreeServicePort> TokenRootsSessionServicePort<T::Node>
    for TokenRootsReader<'_, TokenRootsService<I>, T>
{
    #[inline]
    fn eval_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TokenRootInput<'_, T::Node>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.clear();
                if input.token_plan.all_owners_eligible == Flag::Lowered
                    && input.token_plan.owner_kind_mask[input.facts.kind] == Flag::Lowered
                {
                    return Ok(());
                }
                self.scratch.scratch_tokens.clear();
                if self.scratch.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.scratch
                        .scratch_tokens
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.tree.tokens(
                    input.node,
                    input.token_plan.selection,
                    &mut self.scratch.scratch_tokens,
                );
                if self.scratch.scratch_tokens.is_empty() {
                    return Ok(());
                }
                let owner_kind = input.facts.kind;
                let proper_anc_mask: KindMask =
                    input.ancestors.iter().map(|anc| anc.kind).collect();
                let mut seen_kinds = KindMask::EMPTY;
                let filter_exact_spans = active.has_exact_tok_spans == Flag::Raised;
                for (ti, &tok) in self.scratch.scratch_tokens.iter().enumerate() {
                    let has_prior_same_kind = seen_kinds[tok.kind];
                    seen_kinds.extend([tok.kind]);
                    if filter_exact_spans
                        && exact_tok_span_present(active.active_tok_spans, tok.span)
                            == Flag::Lowered
                    {
                        continue;
                    }
                    let tbytes = slice_span(input.source, tok.span)?;
                    let tk = usize::from(u16::from(tok.kind));
                    let ctx = NodeTokenEvalCtx {
                        active,
                        program: input.program,
                        source: input.source,
                        owner_kind,
                        proper_anc_mask,
                        has_prior_same_kind,
                        ti,
                        tok,
                        tbytes,
                    };
                    let mut visit_clause = |cid: ClauseId| -> Result<(), WalkError> {
                        if let AdmittedTokenHit::Hit(hit) = ctx.evaluate_clause(cid) {
                            out.push(hit);
                        }
                        Ok(())
                    };
                    if let Some(bucket) = input.program.body.node_token_dispatch.get(tk)
                        && bucket.is_empty() == Flag::Lowered
                    {
                        let line_query = resolve_bucket_line_query(
                            bucket,
                            input.source.0,
                            tok.span.start,
                            input.line_starts,
                        );
                        dispatch_fused_bucket(
                            bucket,
                            LiveChunkList::CheckAdmitted(active.admitted),
                            tbytes.0,
                            line_query,
                            OwnerKindQuery::Kind(owner_kind),
                            &mut visit_clause,
                        )?;
                    }
                    if input.program.body.node_any_token_dispatch.is_empty() == Flag::Lowered {
                        let line_query = resolve_bucket_line_query(
                            &input.program.body.node_any_token_dispatch,
                            input.source.0,
                            tok.span.start,
                            input.line_starts,
                        );
                        dispatch_fused_bucket(
                            &input.program.body.node_any_token_dispatch,
                            LiveChunkList::CheckAdmitted(active.admitted),
                            tbytes.0,
                            line_query,
                            OwnerKindQuery::Kind(owner_kind),
                            &mut visit_clause,
                        )?;
                    }
                }
                Ok(())
            })
    }

    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError> {
        let FlatTokenInput {
            program,
            source,
            line_starts,
            selection,
        } = input;
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.clear();
                self.scratch.scratch_tokens.clear();
                if self.scratch.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.scratch
                        .scratch_tokens
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.tree
                    .file_tokens(selection, &mut self.scratch.scratch_tokens);
                TokenRootsService::<I>::run_flat_tokens(
                    self.scratch,
                    active,
                    program,
                    source,
                    line_starts,
                    out,
                )
            })
    }
}
