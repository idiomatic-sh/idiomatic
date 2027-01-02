//! Private zero-closure `FusedBucket` dispatch and line-number lookup helpers for `token_roots`.

use super::super::interface::{LineBucketQuery, LineBucketSlot, LineQueryNumber, RootScanHit};
use super::super::types::{
    AdmittedTokenHit, BucketEvalTarget, BucketHitSink, BucketQuery, FlatEvalCtx, NodeTokenEvalCtx,
    TokenSliceClasses,
};
use super::gate;
use crate::direct_match::concepts::program_ir::schema::{TokenRootMeta, TokenRootPresence};
use crate::direct_match::concepts::vm_fused::schema::{
    ChunkPrefilter, ExactClauseMap, ExactLineKey, ExcludeGroupSlot, ExcludePrefixIndex,
    FusedBucket, LineNumberQuery, LiveChunkList, MinLenIndex, OwnerKindQuery, PrefixByte,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits, Offset};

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

/// Report whether `bucket` contains zero indexed clauses.
#[inline]
pub(super) fn bucket_is_empty(bucket: &FusedBucket) -> Flag {
    if bucket.exact.map.is_empty()
        && bucket.regex_chunks.is_empty()
        && bucket.min_len.entries.is_empty()
        && bucket.exclude_prefixes.entries.is_empty()
        && bucket.exact_line.map.is_empty()
        && bucket.owner_kind.map.is_empty()
        && bucket.kind_only.is_empty()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lazily populate physical line-start byte offsets and resolve the 1-based line of `start`
/// only when `bucket.exact_line` is non-empty.
#[inline]
pub(super) fn resolve_bucket_line_query(
    bucket: &FusedBucket,
    source: SourceBytes<'_>,
    start: Offset,
    line_starts: &mut Vec<Count>,
) -> LineNumberQuery {
    if bucket.exact_line.map.is_empty() {
        return LineNumberQuery::None;
    }
    if line_starts.is_empty() {
        line_starts.push(Count(0));
        let mut next_allowed = 0_usize;
        for pos in memchr::memchr2_iter(b'\n', b'\r', source.0) {
            if pos < next_allowed {
                continue;
            }
            next_allowed =
                if source.0.get(pos) == Some(&b'\r') && source.0.get(pos + 1) == Some(&b'\n') {
                    pos + 2
                } else {
                    pos + 1
                };
            line_starts.push(Count(next_allowed));
        }
    }
    let lo = match usize::try_from(start.0) {
        Ok(val) => val,
        Err(_) => usize::MAX,
    };
    let line = line_starts.partition_point(|entry| entry.0 <= lo);
    LineNumberQuery::OneBased(line)
}

/// Look up exact byte-slice matches inside `exact` with length and ASCII edge-byte pre-filters.
#[inline]
fn exact_lookup<'a>(exact: &'a ExactClauseMap, src: SourceBytes<'_>) -> &'a [ClauseId] {
    if exact.map.is_empty() {
        return &[];
    }
    let bytes = src.0;
    let len = bytes.len();
    if len < exact.min_len || len > exact.max_len {
        return &[];
    }
    if len < 64 && (exact.len_mask & (1_u64 << len)) == 0 {
        return &[];
    }
    if let Some(&first) = bytes.first()
        && first < 128_u8
        && exact
            .first_byte
            .get(usize::from(first >> 6_u32))
            .is_some_and(|&word| (word & (1_u64 << (first & 63_u8))) == 0)
    {
        return &[];
    }
    if let Some(&last) = bytes.last()
        && last < 128_u8
        && exact
            .last_byte
            .get(usize::from(last >> 6_u32))
            .is_some_and(|&word| (word & (1_u64 << (last & 63_u8))) == 0)
    {
        return &[];
    }
    match exact.map.get(bytes) {
        Some(clauses) => clauses,
        None => &[],
    }
}

/// Scan `src` once for ASCII non-whitespace and digit lead bytes.
#[inline]
fn classify_slice_bytes(src: SourceBytes<'_>) -> TokenSliceClasses {
    let mut has_ascii_non_ws = Flag::Lowered;
    let mut has_digit = Flag::Lowered;
    for &byte in src.0 {
        if byte < 128 {
            if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                has_ascii_non_ws = Flag::Raised;
                if byte.is_ascii_digit() {
                    has_digit = Flag::Raised;
                    break;
                }
            }
        } else if matches!(byte, 0xD9 | 0xDB | 0xDF | 0xE0 | 0xE1 | 0xEA | 0xEF | 0xF0) {
            has_digit = Flag::Raised;
        } else {
            // Other non-ASCII bytes do not affect digit or ASCII checks.
        }
    }
    TokenSliceClasses {
        has_ascii_non_ws,
        has_digit,
    }
}

impl NodeTokenEvalCtx<'_> {
    /// Test whether clause `cid` is raised in `self.active.admitted_bits`.
    #[inline]
    fn evaluate_clause(&self, cid: ClauseId) -> Result<AdmittedTokenHit, WalkError> {
        if !self
            .active
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63_usize))) != 0)
        {
            return Ok(AdmittedTokenHit::Skip);
        }
        if let Some(clause) = self.program.body.clauses.get(cid.0)
            && let TokenRootPresence::Token(meta) = &clause.token_root
        {
            if meta.flat_scope == Flag::Raised
                || token_owner_context_matches(meta, self.owner_kind, &self.proper_anc_mask)
                    == Flag::Lowered
            {
                return Ok(AdmittedTokenHit::Skip);
            }
            if meta.require_prior_same_kind == Flag::Raised
                && self.has_prior_same_kind == Flag::Lowered
            {
                return Ok(AdmittedTokenHit::Skip);
            }
        }
        let Some(&gate) = self.program.body.fast_gates.get(cid.0) else {
            return Ok(AdmittedTokenHit::Skip);
        };
        if gate::admit_token_gate(self.program, cid, gate, self.tok, self.source, self.tbytes)?
            == Flag::Lowered
        {
            return Ok(AdmittedTokenHit::Skip);
        }
        Ok(AdmittedTokenHit::Hit(RootScanHit {
            cid,
            token: self.tok,
            field_index: self.token_index,
        }))
    }
}

impl FlatEvalCtx<'_> {
    /// Evaluate one flat-scope clause against `self`, returning a hit if admitted.
    #[inline]
    fn evaluate_clause(&self, cid: ClauseId) -> Result<AdmittedTokenHit, WalkError> {
        if !self
            .active
            .admitted_bits
            .get(cid.0 >> 6_u32)
            .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63_usize))) != 0)
        {
            return Ok(AdmittedTokenHit::Skip);
        }
        let Some(&gate) = self.program.body.fast_gates.get(cid.0) else {
            return Ok(AdmittedTokenHit::Skip);
        };
        if gate::admit_token_gate(self.program, cid, gate, self.tok, self.source, self.tbytes)?
            == Flag::Lowered
        {
            return Ok(AdmittedTokenHit::Skip);
        }
        Ok(AdmittedTokenHit::Hit(RootScanHit {
            cid,
            token: self.tok,
            field_index: Count(0),
        }))
    }
}

impl<'a> BucketEvalTarget<'a> {
    /// Borrow the candidate token's source bytes from the active evaluation context.
    #[inline]
    fn tbytes(self) -> SourceBytes<'a> {
        match self {
            Self::Node(ctx) => ctx.tbytes,
            Self::Flat(ctx) => ctx.tbytes,
        }
    }

    /// Evaluate one candidate clause against the active evaluation context.
    #[inline]
    fn evaluate_clause(self, cid: ClauseId) -> Result<AdmittedTokenHit, WalkError> {
        match self {
            Self::Node(ctx) => ctx.evaluate_clause(cid),
            Self::Flat(ctx) => ctx.evaluate_clause(cid),
        }
    }
}

impl<'a> BucketHitSink<'a, '_> {
    /// Borrow the candidate token or line source bytes.
    #[inline]
    fn bytes(&self) -> SourceBytes<'a> {
        match self {
            Self::Token { target, .. } => target.tbytes(),
            Self::Line { bytes, .. } => *bytes,
        }
    }

    /// Evaluate `cid` (or append directly for line buckets).
    #[inline]
    fn emit_clause(&mut self, cid: ClauseId) -> Result<(), WalkError> {
        match self {
            Self::Token { target, out } => {
                if let AdmittedTokenHit::Hit(hit) = target.evaluate_clause(cid)? {
                    out.push(hit);
                }
            }
            Self::Line { out, .. } => {
                out.push(cid);
            }
        }
        Ok(())
    }

    /// Emit every `min_len` clause satisfied by `src`.
    #[inline]
    fn dispatch_min_len(
        &mut self,
        index: &MinLenIndex,
        src: SourceBytes<'_>,
    ) -> Result<(), WalkError> {
        if index.entries.is_empty() {
            return Ok(());
        }
        let cap = match u16::try_from(src.0.len()) {
            Ok(val) => val,
            Err(_) => u16::MAX,
        };
        let end = index
            .entries
            .partition_point(|&(min_len, _)| min_len <= cap);
        if let Some(matched) = index.entries.get(..end) {
            for &(_, cid) in matched {
                self.emit_clause(cid)?;
            }
        }
        Ok(())
    }

    /// Dispatch all precomputed live regex chunks inside `bucket`.
    #[inline]
    fn dispatch_regex_chunks(
        &mut self,
        bucket: &FusedBucket,
        live_chunks: LiveChunkList<'_>,
        src: SourceBytes<'_>,
    ) -> Result<(), WalkError> {
        if bucket.regex_chunks.is_empty() || live_chunks.0.is_empty() {
            return Ok(());
        }
        let classes = classify_slice_bytes(src);
        let bytes = src.0;
        let mut chunk_pos = 0_usize;
        let mut pat_pos = 0_usize;
        while let Some(&ci) = live_chunks.0.get(chunk_pos) {
            let Some(chunk) = bucket.regex_chunks.get(ci.0) else {
                chunk_pos += 1;
                pat_pos = 0;
                continue;
            };
            if pat_pos == 0 {
                if (chunk.needs_ascii_non_ws == Flag::Raised
                    && classes.has_ascii_non_ws == Flag::Lowered)
                    || (chunk.needs_digit == Flag::Raised && classes.has_digit == Flag::Lowered)
                {
                    chunk_pos += 1;
                    continue;
                }
                if let ChunkPrefilter::AsciiCaseInsensitive(automaton) = &chunk.prefilter
                    && !automaton.0.is_match(bytes)
                {
                    chunk_pos += 1;
                    continue;
                }
                if !chunk.set.0.is_match(bytes) {
                    chunk_pos += 1;
                    continue;
                }
                if let [only_cid] = chunk.clauses.as_ref() {
                    self.emit_clause(*only_cid)?;
                    chunk_pos += 1;
                    continue;
                }
            }
            if let (Some(regex), Some(&cid)) =
                (chunk.patterns.get(pat_pos), chunk.clauses.get(pat_pos))
            {
                if regex.0.is_match(bytes) {
                    self.emit_clause(cid)?;
                }
                pat_pos += 1;
            } else {
                chunk_pos += 1;
                pat_pos = 0;
            }
        }
        Ok(())
    }

    /// Emit every clause in `index` whose excluded prefix does not match `src`.
    #[inline]
    fn dispatch_exclude_prefixes(
        &mut self,
        index: &ExcludePrefixIndex,
        src: SourceBytes<'_>,
    ) -> Result<(), WalkError> {
        if index.entries.is_empty() {
            return Ok(());
        }
        let mut matched_lo = 0_u64;
        let hi_cap = if index.entries.len() >= 64 {
            index.entries.len().min(src.0.len())
        } else {
            0
        };
        let mut matched_hi: Vec<u32> = Vec::with_capacity(hi_cap);
        let mut cur = 0_usize;
        for &byte in src.0 {
            let Some(node) = index.nodes.get(cur) else {
                break;
            };
            let next = if node.edges.len() <= 8 {
                node.edges
                    .iter()
                    .find_map(|edge| (edge.byte.0 == byte).then_some(edge.target.0))
            } else {
                match node
                    .edges
                    .binary_search_by_key(&PrefixByte(byte), |edge| edge.byte)
                {
                    Ok(pos) => node.edges.get(pos).map(|edge| edge.target.0),
                    Err(_) => None,
                }
            };
            let Some(target) = next else {
                break;
            };
            let Ok(next_cur) = usize::try_from(target) else {
                break;
            };
            cur = next_cur;
            if let Some(next_node) = index.nodes.get(cur)
                && let ExcludeGroupSlot::Group(group_id) = next_node.group
            {
                if group_id.0 < 64 {
                    matched_lo |= 1_u64 << group_id.0;
                } else {
                    matched_hi.push(group_id.0);
                }
            }
        }
        if matched_hi.len() > 1 {
            matched_hi.sort_unstable();
        }
        for entry in &index.entries {
            let gid = entry.group.0;
            let excluded = if gid < 64 {
                (matched_lo & (1_u64 << gid)) != 0
            } else {
                matched_hi.binary_search(&gid).is_ok()
            };
            if !excluded {
                self.emit_clause(entry.clause)?;
            }
        }
        Ok(())
    }
    /// Run one canonical zero-closure pass across every native index inside `bucket`.
    #[inline]
    pub(super) fn dispatch_all(
        &mut self,
        bucket: &FusedBucket,
        query: BucketQuery<'_>,
    ) -> Result<(), WalkError> {
        let src = self.bytes();
        for &cid in exact_lookup(&bucket.exact, src) {
            self.emit_clause(cid)?;
        }
        self.dispatch_regex_chunks(bucket, query.live_chunks, src)?;
        self.dispatch_min_len(&bucket.min_len, src)?;
        self.dispatch_exclude_prefixes(&bucket.exclude_prefixes, src)?;
        if let LineNumberQuery::OneBased(line) = query.line_num
            && let Some(cids) = bucket.exact_line.map.get(&ExactLineKey(line))
        {
            for &cid in cids {
                self.emit_clause(cid)?;
            }
        }
        if let OwnerKindQuery::Kind(kind) = query.owner_kind
            && let Some(cids) = bucket.owner_kind.map.get(&kind)
        {
            for &cid in cids {
                self.emit_clause(cid)?;
            }
        }
        for &cid in &bucket.kind_only {
            self.emit_clause(cid)?;
        }
        Ok(())
    }
}

/// Canonical single-pass zero-closure dispatch across every native index inside a `FusedBucket`.
#[inline]
pub(super) fn dispatch_bucket(
    bucket: &FusedBucket,
    target: BucketEvalTarget<'_>,
    query: BucketQuery<'_>,
    out: &mut Vec<RootScanHit>,
) -> Result<(), WalkError> {
    let mut sink = BucketHitSink::Token { target, out };
    sink.dispatch_all(bucket, query)
}

/// Collect all matching line-bucket clause IDs into `out` through the same canonical `FusedBucket` pass.
#[inline]
pub(super) fn collect_line_bucket(
    query: LineBucketQuery<'_>,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError> {
    let bucket = match query.slot {
        LineBucketSlot::Current => &query.program.body.line_dispatch,
        LineBucketSlot::Prev => &query.program.body.line_prev_dispatch,
        LineBucketSlot::Next => &query.program.body.line_next_dispatch,
    };
    let line_num = match query.line_number {
        LineQueryNumber::None => LineNumberQuery::None,
        LineQueryNumber::OneBased(line) => LineNumberQuery::OneBased(line.0),
    };
    let mut sink = BucketHitSink::Line {
        bytes: query.bytes,
        out,
    };
    sink.dispatch_all(
        bucket,
        BucketQuery {
            live_chunks: LiveChunkList(query.live_chunks),
            line_num,
            owner_kind: OwnerKindQuery::None,
        },
    )
}
