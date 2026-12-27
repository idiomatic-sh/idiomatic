//! Profiled `TokenRootsServicePort` implementation.

mod gate;

use self::gate::admit_token_gate;
use super::interface::{
    FlatTokenInput, TokenRootHit, TokenRootInput, TokenRootsServicePort,
    TokenRootsSessionServicePort,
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
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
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

/// Flat range inside `FlatChunkScratch::live_chunks` for one token kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FlatChunkRange {
    /// Raised once this kind's live chunks were populated for the current file.
    scanned: Flag,
    /// Inclusive start index inside `live_chunks`.
    start: u32,
    /// Number of live chunk indices belonging to this kind.
    len: u16,
}

impl FlatChunkRange {
    /// Construct an unscanned empty chunk range.
    const fn unscanned() -> Self {
        Self {
            scanned: Flag::Lowered,
            start: 0,
            len: 0,
        }
    }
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

/// Reusable flat live-chunk scratch owned by `TokenRootsService` for zero-alloc `eval_flat`.
struct FlatChunkScratch {
    /// Reusable flat pool of live regex chunk indices for `eval_flat`.
    live_chunks: Vec<usize>,
    /// Reusable per-token-kind lazy range table into `live_chunks`.
    kind_range: Vec<FlatChunkRange>,
    /// Reusable dirty list of token kinds populated in `kind_range`.
    touched_kinds: Vec<usize>,
    /// Reusable live regex chunk indices for `flat_any_token_dispatch`.
    live_any_chunks: Vec<usize>,
}

impl FlatChunkScratch {
    /// Construct empty flat-chunk scratch buffers.
    const fn new() -> Self {
        Self {
            live_chunks: Vec::new(),
            kind_range: Vec::new(),
            touched_kinds: Vec::new(),
            live_any_chunks: Vec::new(),
        }
    }

    /// Reset reusable `eval_flat` live-chunk scratch while capping retained capacities.
    fn reset(&mut self, kind_count: usize) {
        for &tk in &self.touched_kinds {
            if let Some(entry) = self.kind_range.get_mut(tk) {
                *entry = FlatChunkRange::unscanned();
            }
        }
        self.touched_kinds.clear();
        if self.touched_kinds.capacity() > FLAT_CHUNKS_RETAIN_CAP {
            self.touched_kinds.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
        }
        self.live_chunks.clear();
        if self.live_chunks.capacity() > FLAT_CHUNKS_RETAIN_CAP {
            self.live_chunks.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
        }
        self.live_any_chunks.clear();
        if self.live_any_chunks.capacity() > FLAT_CHUNKS_RETAIN_CAP {
            self.live_any_chunks.shrink_to(FLAT_CHUNKS_RETAIN_CAP);
        }
        if self.kind_range.len() < kind_count {
            self.kind_range
                .resize(kind_count, FlatChunkRange::unscanned());
        }
    }

    /// Populate `live_any_chunks` for `bucket` under `active`.
    fn populate_any_chunks(&mut self, bucket: &FusedBucket, active: ActiveScreenView<'_>) {
        let admitted = AdmittedClauses(active.admitted);
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if admitted.any_live(&chunk.clauses) == Flag::Raised {
                self.live_any_chunks.push(ci);
            }
        }
    }

    /// Lazily populate and return the cached live regex chunk indices for token kind `tk`.
    #[inline]
    fn live_chunks_for_kind(
        &mut self,
        tk: usize,
        bucket: &FusedBucket,
        active: ActiveScreenView<'_>,
    ) -> &[usize] {
        let range = if let Some(entry) = self.kind_range.get(tk).copied()
            && entry.scanned == Flag::Raised
        {
            entry
        } else {
            let start = self.live_chunks.len();
            let admitted = AdmittedClauses(active.admitted);
            for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
                if admitted.any_live(&chunk.clauses) == Flag::Raised {
                    self.live_chunks.push(ci);
                }
            }
            let computed = FlatChunkRange {
                scanned: Flag::Raised,
                start: u32::try_from(start).unwrap_or(0),
                len: u16::try_from(self.live_chunks.len().saturating_sub(start)).unwrap_or(0),
            };
            if let Some(slot) = self.kind_range.get_mut(tk) {
                *slot = computed;
                self.touched_kinds.push(tk);
            }
            computed
        };
        if range.len == 0 {
            return &[];
        }
        let lo = usize::try_from(range.start).unwrap_or(0);
        let hi = lo + usize::from(range.len);
        match self.live_chunks.get(lo..hi) {
            Some(slice) => slice,
            None => &[],
        }
    }
}

/// Stateful token-root evaluator holding reusable scratch buffers and instrumentation.
pub(super) struct TokenRootsService<I> {
    /// Performance instrumentation recorder.
    instruments: I,
    /// Reusable buffer for per-node or per-file syntax tokens.
    scratch_tokens: Vec<SyntaxToken>,
    /// Reusable flat live-chunk scratch for `eval_flat`.
    flat_scratch: FlatChunkScratch,
}

impl<I: Instruments> TokenRootsService<I> {
    /// Construct a new token-roots service bound to `instruments`.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            scratch_tokens: Vec::new(),
            flat_scratch: FlatChunkScratch::new(),
        }
    }
}

impl<I: Instruments> TokenRootsServicePort for TokenRootsService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TokenRootsReader<'a, Self, T>
    where
        Self: 'a;

    fn reset_file(&mut self) {
        let scratch_tokens = &mut self.scratch_tokens;
        let flat_scratch = &mut self.flat_scratch;
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                scratch_tokens.clear();
                if scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    scratch_tokens.shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                flat_scratch.reset(0);
            });
    }
}

/// Per-file token-root reader borrowing the owning token-roots service and one live syntax tree.
pub(super) struct TokenRootsReader<'a, Owner, T> {
    /// Mutable borrow of the owning token-roots service.
    owner: &'a mut Owner,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> TokenRootsReader<'a, Owner, T> {
    /// Bind a token-roots service and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for TokenRootsReader<'a, Owner, T> {
    #[inline]
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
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
    flat_scratch: &'a mut FlatChunkScratch,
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
            let live_idxs = self
                .flat_scratch
                .live_chunks_for_kind(tk, bucket, self.active);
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
                LiveChunkList::Precomputed(&self.flat_scratch.live_any_chunks),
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
                self.owner.scratch_tokens.clear();
                if self.owner.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.owner
                        .scratch_tokens
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.tree.tokens(
                    input.node,
                    input.token_plan.selection,
                    &mut self.owner.scratch_tokens,
                );
                if self.owner.scratch_tokens.is_empty() {
                    return Ok(());
                }
                let owner_kind = input.facts.kind;
                let proper_anc_mask: KindMask =
                    input.ancestors.iter().map(|anc| anc.kind).collect();
                let mut seen_kinds = KindMask::EMPTY;
                let filter_exact_spans = active.has_exact_tok_spans == Flag::Raised;
                for (ti, &tok) in self.owner.scratch_tokens.iter().enumerate() {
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
                self.owner.scratch_tokens.clear();
                if self.owner.scratch_tokens.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.owner
                        .scratch_tokens
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.tree
                    .file_tokens(selection, &mut self.owner.scratch_tokens);
                if self.owner.scratch_tokens.is_empty() {
                    return Ok(());
                }
                let kind_count = program.body.flat_token_dispatch.len();
                self.owner.flat_scratch.reset(kind_count);
                self.owner
                    .flat_scratch
                    .populate_any_chunks(&program.body.flat_any_token_dispatch, active);
                let mut runner = FlatTokenRunner {
                    active,
                    program,
                    source,
                    line_starts,
                    flat_scratch: &mut self.owner.flat_scratch,
                    out,
                };
                for &tok in &self.owner.scratch_tokens {
                    let tbytes = slice_span(source, tok.span)?;
                    runner.eval_token(tok, tbytes)?;
                }
                Ok(())
            })
    }
}
