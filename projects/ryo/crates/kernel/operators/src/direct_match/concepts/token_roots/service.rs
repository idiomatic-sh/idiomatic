//! Profiled `TokenRootsServicePort` implementation.

use super::interface::{
    ChunkCacheMode, ChunkPoolLen, ChunkPoolStart, ClauseIdList, FlatChunkRange, FlatTokenInput,
    LineBucketQuery, RootScanHit, RootScanHitList, RootScanInput, RootScanScratch, TokenKindSlot,
    TokenRootsLexicalSessionServicePort, TokenRootsServicePort, TokenRootsSessionServicePort,
};
use super::types::{
    AdmittedClauses, BucketEvalTarget, BucketQuery, FlatEvalCtx, FlatTokenRunner, NodeTokenEvalCtx,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_fused::schema::{
    FusedBucket, LineNumberQuery, LiveChunkList, OwnerKindQuery,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, SyntaxTokenList};
use ryo_language::{ByteSpan, Count, Flag};
use std::mem;

mod fused;
mod gate;

/// Maximum retained capacity of `scratch_tokens` across files on a worker (32K tokens = 512 KB).
const SCRATCH_TOKENS_RETAIN_CAP: usize = 32_768;
/// Maximum retained capacity of flat live-chunk scratch buffers across files on a worker.
const FLAT_CHUNKS_RETAIN_CAP: usize = 256;

/// Construct an unscanned empty chunk range.
const fn unscanned_chunk_range() -> FlatChunkRange {
    FlatChunkRange {
        scanned: Flag::Lowered,
        start: ChunkPoolStart(0),
        len: ChunkPoolLen(0),
    }
}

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

impl AdmittedClauses<'_> {
    /// Return `Flag::Raised` iff any clause in `clauses` is admitted in `admitted_bits`.
    #[inline]
    fn any_live(self, clauses: &[ClauseId]) -> Flag {
        for cid in clauses {
            if self
                .0
                .get(cid.0 >> 6_u32)
                .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63_usize))) != 0)
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

impl RootScanScratch {
    /// Reset reusable live-chunk scratch while capping retained capacities.
    fn reset_chunk_scratch(&mut self, kind_count: Count) {
        for &tk in &self.touched_kinds {
            if let Some(entry) = self.kind_range.get_mut(tk.0) {
                *entry = unscanned_chunk_range();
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
        if self.kind_range.len() < kind_count.0 {
            self.kind_range
                .resize(kind_count.0, unscanned_chunk_range());
        }
        self.chunk_cache_mode = ChunkCacheMode::Unprimed;
    }

    /// Populate `live_any_chunks` for `bucket` under `active`.
    fn populate_any_chunks(&mut self, bucket: &FusedBucket, active: ActiveScreenView<'_>) {
        let admitted = AdmittedClauses(active.admitted_bits);
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if admitted.any_live(&chunk.clauses) == Flag::Raised {
                self.live_any_chunks.push(Count(ci));
            }
        }
    }

    /// Lazily populate and return the cached live regex chunk indices for token kind `tk`.
    #[inline]
    fn live_chunks_for_kind(
        &mut self,
        tk: TokenKindSlot,
        bucket: &FusedBucket,
        active: ActiveScreenView<'_>,
    ) -> Result<&[Count], WalkError> {
        if bucket.regex_chunks.is_empty() {
            return Ok(&[]);
        }
        if self.kind_range.len() <= tk.0 {
            self.kind_range.resize(tk.0 + 1, unscanned_chunk_range());
        }
        let range = if let Some(entry) = self.kind_range.get(tk.0).copied()
            && entry.scanned == Flag::Raised
        {
            entry
        } else {
            let start = self.live_chunks.len();
            let admitted = AdmittedClauses(active.admitted_bits);
            for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
                if admitted.any_live(&chunk.clauses) == Flag::Raised {
                    self.live_chunks.push(Count(ci));
                }
            }
            let Ok(start_u32) = u32::try_from(start) else {
                return Err(WalkError::Library);
            };
            let Ok(len_u16) = u16::try_from(self.live_chunks.len().saturating_sub(start)) else {
                return Err(WalkError::Library);
            };
            let computed = FlatChunkRange {
                scanned: Flag::Raised,
                start: ChunkPoolStart(start_u32),
                len: ChunkPoolLen(len_u16),
            };
            if let Some(slot) = self.kind_range.get_mut(tk.0) {
                *slot = computed;
                self.touched_kinds.push(tk);
            }
            computed
        };
        if range.len.0 == 0 {
            return Ok(&[]);
        }
        let Ok(lo) = usize::try_from(range.start.0) else {
            return Err(WalkError::Library);
        };
        let hi = lo + usize::from(range.len.0);
        match self.live_chunks.get(lo..hi) {
            Some(slice) => Ok(slice),
            None => Ok(&[]),
        }
    }

    /// Ensure `kind_range`, `live_chunks`, and `live_any_chunks` are primed for `eval_node`.
    #[inline]
    fn ensure_node_mode(
        &mut self,
        node_kind_count: Count,
        any_bucket: &FusedBucket,
        active: ActiveScreenView<'_>,
    ) {
        if self.chunk_cache_mode == ChunkCacheMode::Node {
            return;
        }
        self.reset_chunk_scratch(node_kind_count);
        if fused::bucket_is_empty(any_bucket) == Flag::Lowered {
            self.populate_any_chunks(any_bucket, active);
        }
        self.chunk_cache_mode = ChunkCacheMode::Node;
    }

    /// Evaluate flat token-root clauses across already-collected `self.scratch_tokens`.
    fn run_flat_tokens(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut Vec<RootScanHit>,
    ) -> Result<(), WalkError> {
        if self.scratch_tokens.0.is_empty() {
            return Ok(());
        }
        let kind_count = Count(input.program.body.flat_token_dispatch.len());
        self.reset_chunk_scratch(kind_count);
        self.populate_any_chunks(&input.program.body.flat_any_token_dispatch, active);
        self.chunk_cache_mode = ChunkCacheMode::Flat;
        let tokens = mem::take(&mut self.scratch_tokens.0);
        let mut runner = FlatTokenRunner {
            active,
            program: input.program,
            source: input.source,
            line_starts: input.line_starts,
            scratch: self,
            out,
        };
        let mut res = Ok(());
        for &tok in &tokens {
            match slice_span(input.source, tok.span) {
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
        self.scratch_tokens.0 = tokens;
        res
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
}

impl<I: Instruments> TokenRootsServicePort for TokenRootsService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TokenRootsReader<'a, Self, T>
    where
        Self: 'a;

    type LexicalSession<'a, L: LexicalFileServicePort + 'a>
        = TokenRootsLexicalReader<'a, Self, L>
    where
        Self: 'a;

    fn new_scratch(&self) -> RootScanScratch {
        RootScanScratch {
            scratch_tokens: SyntaxTokenList(Vec::new()),
            live_chunks: Vec::new(),
            kind_range: Vec::new(),
            touched_kinds: Vec::new(),
            live_any_chunks: Vec::new(),
            chunk_cache_mode: ChunkCacheMode::Unprimed,
        }
    }

    fn reset_file(&self, scratch: &mut RootScanScratch) {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                scratch.scratch_tokens.0.clear();
                if scratch.scratch_tokens.0.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    scratch
                        .scratch_tokens
                        .0
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                scratch.reset_chunk_scratch(Count(0));
            });
    }

    #[inline]
    fn collect_line_bucket(
        &self,
        query: LineBucketQuery<'_>,
        out: &mut ClauseIdList,
    ) -> Result<(), WalkError> {
        fused::collect_line_bucket(query, &mut out.0)
    }
}

/// Per-file token-root reader borrowing the stateless service, worker scratch, and one live syntax tree.
pub(super) struct TokenRootsReader<'a, Owner, T> {
    /// Immutable borrow of the owning token-roots service.
    owner: &'a Owner,
    /// Reusable per-worker scratch buffers.
    scratch: &'a mut RootScanScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
}

impl<'a, Owner, T> TokenRootsReader<'a, Owner, T> {
    /// Bind a token-roots service, worker scratch, and syntax tree for one file walk.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut RootScanScratch, tree: &'a T) -> Self {
        Self {
            owner,
            scratch,
            tree,
        }
    }
}

impl<'a, Owner, T> From<(&'a Owner, &'a mut RootScanScratch, &'a T)>
    for TokenRootsReader<'a, Owner, T>
{
    #[inline]
    fn from((owner, scratch, tree): (&'a Owner, &'a mut RootScanScratch, &'a T)) -> Self {
        Self::with(owner, scratch, tree)
    }
}

/// Per-file lexical token-root reader borrowing the stateless service, worker scratch, and lexical file.
pub(super) struct TokenRootsLexicalReader<'a, Owner, L> {
    /// Immutable borrow of the owning token-roots service.
    owner: &'a Owner,
    /// Reusable per-worker scratch buffers.
    scratch: &'a mut RootScanScratch,
    /// Borrow of the lexical-only file token stream.
    lexical: &'a L,
}

impl<'a, Owner, L> TokenRootsLexicalReader<'a, Owner, L> {
    /// Bind a token-roots service, worker scratch, and lexical file for one rejected-file pass.
    #[inline]
    pub(super) fn with(owner: &'a Owner, scratch: &'a mut RootScanScratch, lexical: &'a L) -> Self {
        Self {
            owner,
            scratch,
            lexical,
        }
    }
}

impl<'a, Owner, L> From<(&'a Owner, &'a mut RootScanScratch, &'a L)>
    for TokenRootsLexicalReader<'a, Owner, L>
{
    #[inline]
    fn from((owner, scratch, lexical): (&'a Owner, &'a mut RootScanScratch, &'a L)) -> Self {
        Self::with(owner, scratch, lexical)
    }
}

impl<I: Instruments, L: LexicalFileServicePort> TokenRootsLexicalSessionServicePort
    for TokenRootsLexicalReader<'_, TokenRootsService<I>, L>
{
    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.0.clear();
                self.scratch.scratch_tokens.0.clear();
                if self.scratch.scratch_tokens.0.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.scratch
                        .scratch_tokens
                        .0
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.lexical
                    .file_tokens(input.selection, &mut self.scratch.scratch_tokens);
                self.scratch.run_flat_tokens(active, input, &mut out.0)
            })
    }
}

impl NodeTokenEvalCtx<'_> {
    /// Dispatch one non-empty AST-owned fused bucket for `self.tok`.
    #[inline]
    fn dispatch_bucket(
        &self,
        bucket: &FusedBucket,
        live_chunks: LiveChunkList<'_>,
        line_num: LineNumberQuery,
        out: &mut Vec<RootScanHit>,
    ) -> Result<(), WalkError> {
        fused::dispatch_bucket(
            bucket,
            BucketEvalTarget::Node(self),
            BucketQuery {
                live_chunks,
                line_num,
                owner_kind: OwnerKindQuery::Kind(self.owner_kind),
            },
            out,
        )
    }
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
        let tk = TokenKindSlot(usize::from(u16::from(tok.kind)));
        if let Some(bucket) = self.program.body.flat_token_dispatch.get(tk.0)
            && fused::bucket_is_empty(bucket) == Flag::Lowered
        {
            let live_idxs = self.scratch.live_chunks_for_kind(tk, bucket, self.active)?;
            let line_num = fused::resolve_bucket_line_query(
                bucket,
                self.source,
                tok.span.start,
                self.line_starts,
            );
            fused::dispatch_bucket(
                bucket,
                BucketEvalTarget::Flat(&ctx),
                BucketQuery {
                    live_chunks: LiveChunkList(live_idxs),
                    line_num,
                    owner_kind: OwnerKindQuery::None,
                },
                self.out,
            )?;
        }
        if fused::bucket_is_empty(&self.program.body.flat_any_token_dispatch) == Flag::Lowered {
            let line_num = fused::resolve_bucket_line_query(
                &self.program.body.flat_any_token_dispatch,
                self.source,
                tok.span.start,
                self.line_starts,
            );
            fused::dispatch_bucket(
                &self.program.body.flat_any_token_dispatch,
                BucketEvalTarget::Flat(&ctx),
                BucketQuery {
                    live_chunks: LiveChunkList(&self.scratch.live_any_chunks),
                    line_num,
                    owner_kind: OwnerKindQuery::None,
                },
                self.out,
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
        input: RootScanInput<'_, T::Node>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError> {
        out.0.clear();
        if input.token_plan.all_owners_eligible == Flag::Lowered
            && input.token_plan.owner_kind_mask[input.facts.kind] == Flag::Lowered
        {
            return Ok(());
        }
        self.scratch.scratch_tokens.0.clear();
        if self.scratch.scratch_tokens.0.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
            self.scratch
                .scratch_tokens
                .0
                .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
        }
        self.tree.tokens(
            input.node,
            input.token_plan.selection,
            &mut self.scratch.scratch_tokens,
        );
        if self.scratch.scratch_tokens.0.is_empty() {
            return Ok(());
        }
        let owner_kind = input.facts.kind;
        let proper_anc_mask: KindMask = if input.token_plan.needs_anc_mask == Flag::Raised {
            input.ancestors.iter().map(|anc| anc.kind).collect()
        } else {
            KindMask::EMPTY
        };
        let mut seen_kinds = KindMask::EMPTY;
        let tokens = mem::take(&mut self.scratch.scratch_tokens.0);
        let any_bucket = &input.program.body.node_any_token_dispatch;
        let has_any_bucket = fused::bucket_is_empty(any_bucket) == Flag::Lowered;
        self.scratch.ensure_node_mode(
            Count(input.program.body.node_token_dispatch.len()),
            any_bucket,
            active,
        );
        let outcome = (|| -> Result<(), WalkError> {
            for (ti, &tok) in tokens.iter().enumerate() {
                let has_prior_same_kind = seen_kinds[tok.kind];
                seen_kinds.extend([tok.kind]);
                let tbytes = slice_span(input.source, tok.span)?;
                let tk = TokenKindSlot(usize::from(u16::from(tok.kind)));
                let ctx = NodeTokenEvalCtx {
                    active,
                    program: input.program,
                    source: input.source,
                    owner_kind,
                    proper_anc_mask,
                    has_prior_same_kind,
                    token_index: Count(ti),
                    tok,
                    tbytes,
                };
                if let Some(bucket) = input.program.body.node_token_dispatch.get(tk.0)
                    && fused::bucket_is_empty(bucket) == Flag::Lowered
                {
                    let live_idxs = self.scratch.live_chunks_for_kind(tk, bucket, active)?;
                    let line_num = fused::resolve_bucket_line_query(
                        bucket,
                        input.source,
                        tok.span.start,
                        input.line_starts,
                    );
                    ctx.dispatch_bucket(bucket, LiveChunkList(live_idxs), line_num, &mut out.0)?;
                }
                if has_any_bucket {
                    let line_num = fused::resolve_bucket_line_query(
                        any_bucket,
                        input.source,
                        tok.span.start,
                        input.line_starts,
                    );
                    ctx.dispatch_bucket(
                        any_bucket,
                        LiveChunkList(&self.scratch.live_any_chunks),
                        line_num,
                        &mut out.0,
                    )?;
                }
            }
            Ok(())
        })();
        self.scratch.scratch_tokens.0 = tokens;
        outcome
    }

    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.0.clear();
                self.scratch.scratch_tokens.0.clear();
                if self.scratch.scratch_tokens.0.capacity() > SCRATCH_TOKENS_RETAIN_CAP {
                    self.scratch
                        .scratch_tokens
                        .0
                        .shrink_to(SCRATCH_TOKENS_RETAIN_CAP);
                }
                self.tree
                    .file_tokens(input.selection, &mut self.scratch.scratch_tokens);
                self.scratch.run_flat_tokens(active, input, &mut out.0)
            })
    }
}
