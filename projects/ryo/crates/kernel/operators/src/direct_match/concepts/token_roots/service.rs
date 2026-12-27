//! Profiled `TokenRootsServicePort` implementation.

use super::interface::{
    FlatTokenInput, TokenRootHit, TokenRootInput, TokenRootsServicePort,
    TokenRootsSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::fused::{
    LiveChunkList, OwnerKindQuery, dispatch_fused_bucket, resolve_bucket_line_query,
};
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::concepts::vm_ir::trie::{FusedBucket, FusedRegexChunk};
use crate::direct_match::schema::internal::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, TokenRootMeta, TokenRootPresence,
};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte < 128 {
        let word_idx = usize::from(byte >> 6_u8);
        if let Some(&word) = mask.get(word_idx)
            && (word & (1_u64 << (byte & 63_u8))) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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

/// Test whether a compiled literal needle appears in `hay`.
#[inline]
fn needle_is_in(needle: &CompiledNeedle, hay: SourceBytes<'_>) -> Flag {
    let matched = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay.0).is_some(),
        CompiledNeedle::NonAscii => !hay.0.is_ascii(),
        CompiledNeedle::Finder(_, finder) => finder.is_match(hay.0) == Flag::Raised,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Maximum retained capacity of `scratch_tokens` across files on a worker.
const SCRATCH_TOKENS_RETAIN_CAP: usize = 256;
/// Maximum retained capacity of flat live-chunk scratch buffers across files on a worker.
const FLAT_CHUNKS_RETAIN_CAP: usize = 256;

/// Flat range inside `TokenRootsService::flat_live_chunks` for one token kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FlatChunkRange {
    /// Raised once this kind's live chunks were populated for the current file.
    scanned: Flag,
    /// Inclusive start index inside `flat_live_chunks`.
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

/// Test whether any compiled literal pattern in a disjunction appears in `hay`.
#[inline]
fn any_needle_matches(patterns: &[CompiledNeedle], hay: SourceBytes<'_>) -> Flag {
    if patterns
        .iter()
        .any(|pattern| needle_is_in(pattern, hay) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether every required needle disjunction is satisfied by `hay`.
#[inline]
fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(patterns) in needles {
        if any_needle_matches(patterns, hay) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Evaluate a compiled token regex against `hay`.
#[inline]
fn token_regex_matches(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            hay.0.len() == 1
                && hay
                    .0
                    .first()
                    .is_some_and(|&byte| ascii_mask_contains(mask, byte) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(detail) => {
            hay.0.starts_with(&detail.prefix)
                && hay.0.len() >= detail.prefix.len() + usize::from(detail.min_rep)
                && hay.0.get(detail.prefix.len()..).is_some_and(|tail| {
                    tail.iter()
                        .all(|&byte| ascii_mask_contains(&detail.class, byte) == Flag::Raised)
                })
        }
        CompiledRegex::AnyAsciiOrWords(detail) => {
            hay.0
                .iter()
                .any(|&byte| ascii_mask_contains(&detail.mask, byte) == Flag::Raised)
                || detail
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail
                    .prefixes
                    .iter()
                    .any(|prefix| hay.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail.regex.is_match(hay.0) == Flag::Raised
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Test whether `start` is preceded only by horizontal whitespace back to the start of its line.
#[inline]
fn is_line_head(source: SourceBytes<'_>, start: Offset) -> Flag {
    let idx = usize::try_from(start.0).unwrap_or(0);
    for &byte in source.0.get(..idx).unwrap_or_default().iter().rev() {
        if byte == b'\n' || byte == b'\r' {
            return Flag::Raised;
        }
        if byte != b' ' && byte != b'\t' && byte != 0x0c {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Run fast-gate and token-root checks for a single candidate clause on `tok`.
#[inline]
fn admit_token_gate(
    program: &DirectProgram,
    cid: ClauseId,
    gate: ClauseFastGate,
    tok: SyntaxToken,
    source: SourceBytes<'_>,
    tbytes: SourceBytes<'_>,
) -> Flag {
    if tbytes.0.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, tbytes.0).is_some()
        } else {
            memchr::memchr(gate.needle_a, tbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = tbytes.0.first()
        && byte < 128
        && ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0
        && needles_ok(&clause.root_needles, tbytes) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if let TokenRootPresence::Token(meta) = &clause.token_root {
        if meta.require_line_head == Flag::Raised
            && is_line_head(source, tok.span.start) == Flag::Lowered
        {
            return Flag::Lowered;
        }
        if !meta.root_matches.is_empty()
            && !meta
                .root_matches
                .iter()
                .all(|regex| token_regex_matches(regex, tbytes) == Flag::Raised)
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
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

/// Check whether a token-root clause's owner and ancestor-kind requirements hold.
#[inline]
fn token_owner_context_matches<Node>(
    meta: &TokenRootMeta,
    owner_kind: KindBits,
    ancestors: &[AncestorFrame<Node>],
) -> Flag {
    if meta.has_owner_kinds == Flag::Raised && meta.owner_kinds[owner_kind] == Flag::Lowered {
        return Flag::Lowered;
    }
    if meta.has_req_anc == Flag::Raised
        && meta.req_anc_kinds[owner_kind] == Flag::Lowered
        && !ancestors
            .iter()
            .any(|anc| meta.req_anc_kinds[anc.kind] == Flag::Raised)
    {
        return Flag::Lowered;
    }
    if meta.has_req_proper_anc == Flag::Raised
        && !ancestors
            .iter()
            .any(|anc| meta.req_proper_anc_kinds[anc.kind] == Flag::Raised)
    {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Test whether any clause inside `chunk` is admitted by `active`.
#[inline]
fn chunk_is_live(chunk: &FusedRegexChunk, active: ActiveScreenView<'_>) -> Flag {
    if chunk
        .clauses
        .iter()
        .any(|cid| active.admitted.get(cid.0) == Some(&Flag::Raised))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Append live regex chunk indices for `bucket` under `active` into flat `out`.
#[inline]
fn append_live_bucket_chunks(
    bucket: &FusedBucket,
    active: ActiveScreenView<'_>,
    out: &mut Vec<usize>,
) {
    for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
        if chunk_is_live(chunk, active) == Flag::Raised {
            out.push(ci);
        }
    }
}

/// Collect live regex chunk indices for `bucket` under `active` into flat `out`.
#[inline]
fn collect_live_bucket_chunks(
    bucket: &FusedBucket,
    active: ActiveScreenView<'_>,
    out: &mut Vec<usize>,
) -> FlatChunkRange {
    let start = out.len();
    append_live_bucket_chunks(bucket, active, out);
    FlatChunkRange {
        scanned: Flag::Raised,
        start: u32::try_from(start).unwrap_or(0),
        len: u16::try_from(out.len().saturating_sub(start)).unwrap_or(0),
    }
}

/// Context shared when evaluating flat-scope token buckets for a single token.
struct FlatEvalCtx<'a, Node> {
    /// Active screen view for the current file.
    active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Full source bytes of the file.
    source: SourceBytes<'a>,
    /// Root owner frame attached to flat token hits.
    root_owner: AncestorFrame<Node>,
    /// Current token under evaluation.
    tok: SyntaxToken,
    /// Token source byte slice.
    tbytes: SourceBytes<'a>,
}

/// Check a single flat-scope clause against `ctx` and push a hit if admitted.
#[inline]
fn check_flat_clause<Node>(
    ctx: &FlatEvalCtx<'_, Node>,
    cid: ClauseId,
    out: &mut Vec<TokenRootHit<Node>>,
) where
    Node: Copy,
{
    if ctx.active.admitted.get(cid.0) != Some(&Flag::Raised) {
        return;
    }
    let Some(&gate) = ctx.program.body.fast_gates.get(cid.0) else {
        return;
    };
    if admit_token_gate(ctx.program, cid, gate, ctx.tok, ctx.source, ctx.tbytes) == Flag::Lowered {
        return;
    }
    out.push(TokenRootHit {
        cid,
        owner: ctx.root_owner,
        token: ctx.tok,
        field_index: Count(0),
    });
}

/// Borrowed context for evaluating one AST-owned candidate token inside `eval_node`.
struct NodeTokenEvalCtx<'a, Node> {
    /// Active screen view for the current file.
    active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    program: &'a DirectProgram,
    /// Full file source bytes.
    source: SourceBytes<'a>,
    /// Owning AST ancestor frame.
    owner: AncestorFrame<Node>,
    /// Proper AST ancestor frames enclosing `owner`.
    ancestors: &'a [AncestorFrame<Node>],
    /// Direct token slice owned by `owner`.
    tokens: &'a [SyntaxToken],
    /// Zero-based index of `tok` within `tokens`.
    ti: usize,
    /// Token currently under evaluation.
    tok: SyntaxToken,
    /// Raw bytes of `tok`.
    tbytes: SourceBytes<'a>,
}

/// Evaluate one candidate AST-owned token-root clause on `ctx` and record any hit.
#[inline]
fn check_node_token_clause<Node>(
    ctx: &NodeTokenEvalCtx<'_, Node>,
    cid: ClauseId,
    out: &mut Vec<TokenRootHit<Node>>,
) where
    Node: Copy,
{
    if ctx.active.admitted.get(cid.0) != Some(&Flag::Raised) {
        return;
    }
    if let Some(clause) = ctx.program.body.clauses.get(cid.0)
        && let TokenRootPresence::Token(meta) = &clause.token_root
    {
        if meta.flat_scope == Flag::Raised
            || token_owner_context_matches(meta, ctx.owner.kind, ctx.ancestors) == Flag::Lowered
        {
            return;
        }
        if meta.require_prior_same_kind == Flag::Raised
            && !ctx
                .tokens
                .get(..ctx.ti)
                .is_some_and(|prior| prior.iter().any(|prev| prev.kind == ctx.tok.kind))
        {
            return;
        }
    }
    let Some(&gate) = ctx.program.body.fast_gates.get(cid.0) else {
        return;
    };
    if admit_token_gate(ctx.program, cid, gate, ctx.tok, ctx.source, ctx.tbytes) == Flag::Lowered {
        return;
    }
    out.push(TokenRootHit {
        cid,
        owner: ctx.owner,
        token: ctx.tok,
        field_index: Count(ctx.ti),
    });
}

/// Dispatch one flat-scope token against its kind-indexed and wildcard fused buckets.
#[inline]
fn eval_flat_token<Node>(
    ctx: &FlatEvalCtx<'_, Node>,
    line_starts: &mut Vec<Count>,
    flat_scratch: &mut FlatChunkScratch,
    out: &mut Vec<TokenRootHit<Node>>,
) -> Result<(), WalkError>
where
    Node: Copy,
{
    let tk = usize::from(u16::from(ctx.tok.kind));
    if let Some(bucket) = ctx.program.body.flat_token_dispatch.get(tk)
        && bucket.is_empty() == Flag::Lowered
    {
        let range = if let Some(entry) = flat_scratch.kind_range.get(tk).copied()
            && entry.scanned == Flag::Raised
        {
            entry
        } else {
            let computed =
                collect_live_bucket_chunks(bucket, ctx.active, &mut flat_scratch.live_chunks);
            if let Some(slot) = flat_scratch.kind_range.get_mut(tk) {
                *slot = computed;
                flat_scratch.touched_kinds.push(tk);
            }
            computed
        };
        let lo = usize::try_from(range.start).unwrap_or(0);
        let hi = lo + usize::from(range.len);
        let live_idxs = if range.len == 0 {
            &[][..]
        } else {
            flat_scratch.live_chunks.get(lo..hi).unwrap_or(&[][..])
        };
        let line_query =
            resolve_bucket_line_query(bucket, ctx.source.0, ctx.tok.span.start, line_starts);
        dispatch_fused_bucket(
            bucket,
            LiveChunkList::Precomputed(live_idxs),
            ctx.tbytes.0,
            line_query,
            OwnerKindQuery::None,
            |cid| {
                check_flat_clause(ctx, cid, out);
                Ok::<(), WalkError>(())
            },
        )?;
    }
    if ctx.program.body.flat_any_token_dispatch.is_empty() == Flag::Lowered {
        let line_query = resolve_bucket_line_query(
            &ctx.program.body.flat_any_token_dispatch,
            ctx.source.0,
            ctx.tok.span.start,
            line_starts,
        );
        dispatch_fused_bucket(
            &ctx.program.body.flat_any_token_dispatch,
            LiveChunkList::Precomputed(&flat_scratch.live_any_chunks),
            ctx.tbytes.0,
            line_query,
            OwnerKindQuery::None,
            |cid| {
                check_flat_clause(ctx, cid, out);
                Ok::<(), WalkError>(())
            },
        )?;
    }
    Ok(())
}

impl<I: Instruments, T: SyntaxTreeServicePort> TokenRootsSessionServicePort<T::Node>
    for TokenRootsReader<'_, TokenRootsService<I>, T>
{
    #[inline]
    fn eval_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TokenRootInput<'_, T::Node>,
        out: &mut Vec<TokenRootHit<T::Node>>,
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
                let owner = AncestorFrame {
                    node: input.node,
                    kind: input.facts.kind,
                };
                let filter_exact_spans = active.has_exact_tok_spans == Flag::Raised;
                for (ti, &tok) in self.owner.scratch_tokens.iter().enumerate() {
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
                        owner,
                        ancestors: input.ancestors,
                        tokens: &self.owner.scratch_tokens,
                        ti,
                        tok,
                        tbytes,
                    };
                    let mut visit_clause = |cid: ClauseId| -> Result<(), WalkError> {
                        check_node_token_clause(&ctx, cid, out);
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
                            OwnerKindQuery::Kind(owner.kind),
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
                            OwnerKindQuery::Kind(owner.kind),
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
        input: FlatTokenInput<'_, T::Node>,
        out: &mut Vec<TokenRootHit<T::Node>>,
    ) -> Result<(), WalkError> {
        let FlatTokenInput {
            program,
            source,
            line_starts,
            selection,
            root_owner,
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
                append_live_bucket_chunks(
                    &program.body.flat_any_token_dispatch,
                    active,
                    &mut self.owner.flat_scratch.live_any_chunks,
                );
                for &tok in &self.owner.scratch_tokens {
                    let tbytes = slice_span(source, tok.span)?;
                    let ctx = FlatEvalCtx {
                        active,
                        program,
                        source,
                        root_owner,
                        tok,
                        tbytes,
                    };
                    eval_flat_token(&ctx, line_starts, &mut self.owner.flat_scratch, out)?;
                }
                Ok(())
            })
    }
}
