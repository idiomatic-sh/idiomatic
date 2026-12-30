//! Pure inline local-predicate, `MatchedHits`, and fused line-bucket dispatch helpers for `walk_pass`.

use super::super::types::{BucketCollector, LineByteProfile, WalkAsciiMask, WalkPassAsciiByte};
use crate::direct_match::concepts::binding_root::schema::RootKindCheck;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::FactBytes;
use crate::direct_match::concepts::vm_fused::schema::{
    ChunkPrefilter, ExactClauseMap, ExactLineKey, ExcludeGroupId, ExcludeGroupSlot,
    ExcludePrefixIndex, FusedBucket, FusedRegexChunk, LineNumberQuery, LiveChunkList, PrefixByte,
};
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseId, CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, JoinAffix,
    KindFilter, RequiredNeedle, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_ops::schema::SourceCheckData;
use crate::direct_match::schema::{DirectProgram, RuleOrdinal};
use memchr::memmem;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::cells::types::Integer;
use std::cmp::Ordering;

/// Initial capacity when `>= 64` distinct excluded prefixes match one candidate line.
const MATCHED_HI_INIT_CAP: usize = 8;

/// Clear all stored hits while capping retained capacities to bound worker RSS.
#[inline]
pub(super) fn clear_matched_hits_bounded<Node>(
    hits: &mut MatchedHits<Node>,
    max_headers: Count,
    max_bindings: Count,
    max_anc: Count,
) {
    hits.headers.clear();
    if hits.headers.capacity() > max_headers.0 {
        hits.headers.shrink_to(max_headers.0);
    }
    hits.bindings.clear();
    if hits.bindings.capacity() > max_bindings.0 {
        hits.bindings.shrink_to(max_bindings.0);
    }
    hits.anc_counts.clear();
    if hits.anc_counts.capacity() > max_anc.0 {
        hits.anc_counts.shrink_to(max_anc.0);
    }
}

/// Test whether a trie node identifier is the empty sentinel.
#[inline]
pub(super) const fn trie_is_empty(id: TrieId) -> Flag {
    if id.0 == TRIE_EMPTY.0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` iff `rule` consists solely of syntax-independent clauses.
#[inline]
pub(super) fn is_rule_syntax_independent(program: &DirectProgram, rule: RuleOrdinal) -> Flag {
    match program.body.syntax_independent_rules.get(rule.0) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Return `Flag::Raised` iff `kind` satisfies `check`.
#[inline]
pub(super) fn root_kind_matches(check: &RootKindCheck, kind: KindBits) -> Flag {
    match check {
        RootKindCheck::Single(expected) => {
            if *expected == kind {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        RootKindCheck::Mask(mask) => mask[kind],
    }
}

/// Test whether `kind` matches `filter`.
#[inline]
pub(super) fn kind_filter_matches(filter: &KindFilter, kind: KindBits) -> Flag {
    let matched = match filter {
        KindFilter::Any => true,
        KindFilter::One(first) => *first == kind,
        KindFilter::Two(first, second) => *first == kind || *second == kind,
        KindFilter::Mask(mask) => mask[kind] == Flag::Raised,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Apply `op` to a comparison `Ordering`.
#[inline]
pub(super) const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::In
        | Comparison::NotIn
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Apply an optional prefix/suffix strip affix to `bytes`.
#[inline]
pub(super) fn apply_join_affix<'a>(affix: &JoinAffix, bytes: SourceBytes<'a>) -> SourceBytes<'a> {
    match affix {
        JoinAffix::None | JoinAffix::Add(_) => bytes,
        JoinAffix::StripPrefix(prefix) => {
            SourceBytes(bytes.0.strip_prefix(prefix.as_ref()).unwrap_or(bytes.0))
        }
        JoinAffix::StripSuffix(suffix) => {
            SourceBytes(bytes.0.strip_suffix(suffix.as_ref()).unwrap_or(bytes.0))
        }
    }
}

/// Return `Flag::Raised` iff `bucket` contains zero indexed clauses.
#[inline]
pub(super) fn fused_bucket_is_empty(bucket: &FusedBucket) -> Flag {
    let empty = bucket.exact.map.is_empty()
        && bucket.regex_chunks.is_empty()
        && bucket.min_len.entries.is_empty()
        && bucket.exclude_prefixes.entries.is_empty()
        && bucket.exact_line.map.is_empty()
        && bucket.owner_kind.map.is_empty()
        && bucket.kind_only.is_empty();
    if empty { Flag::Raised } else { Flag::Lowered }
}

/// Iterate every clause ordinal indexed anywhere inside `bucket`.
pub(super) fn fused_bucket_clauses(bucket: &FusedBucket) -> impl Iterator<Item = ClauseId> + '_ {
    bucket
        .exact
        .unique_clauses
        .iter()
        .copied()
        .chain(
            bucket
                .regex_chunks
                .iter()
                .flat_map(|chunk| chunk.clauses.iter().copied()),
        )
        .chain(bucket.min_len.entries.iter().map(|&(_, cid)| cid))
        .chain(bucket.exclude_prefixes.entries.iter().map(|e| e.clause))
        .chain(bucket.exact_line.unique_clauses.iter().copied())
        .chain(bucket.owner_kind.unique_clauses.iter().copied())
        .chain(bucket.kind_only.iter().copied())
}

/// Lazily build and borrow 0-based physical line-start offsets for `src`.
pub(super) fn ensure_line_starts<'a>(
    src: SourceBytes<'_>,
    cache: &'a mut Vec<Count>,
) -> &'a [Count] {
    if cache.is_empty() {
        cache.push(Count(0));
        let mut skip_lf = Flag::Lowered;
        for idx in memchr::memchr2_iter(b'\n', b'\r', src.0) {
            if skip_lf == Flag::Raised && src.0.get(idx) == Some(&b'\n') {
                skip_lf = Flag::Lowered;
                continue;
            }
            skip_lf = Flag::Lowered;
            if src.0.get(idx) == Some(&b'\r') && src.0.get(idx + 1) == Some(&b'\n') {
                skip_lf = Flag::Raised;
                cache.push(Count(idx + 2));
            } else {
                cache.push(Count(idx + 1));
            }
        }
    }
    cache
}

/// Return `Flag::Raised` iff `bytes` satisfies `data.allow` and is absent from `data.exclude`.
#[inline]
pub(super) fn source_check_matches(data: &SourceCheckData, bytes: SourceBytes<'_>) -> Flag {
    let mut group_idx = 0_usize;
    let mut word_idx = 0_usize;
    while let Some(group) = data.allow.get(group_idx) {
        let Some(word) = group.get(word_idx) else {
            return Flag::Lowered;
        };
        if word.as_ref() == bytes.0 {
            group_idx += 1;
            word_idx = 0;
        } else {
            word_idx += 1;
        }
    }
    if !data.exclude.is_empty() && data.exclude.iter().any(|word| word.as_ref() == bytes.0) {
        return Flag::Lowered;
    }
    Flag::Raised
}

/// Test whether all conjunctive required-needle groups occur in `hay` (single flat loop).
#[inline]
pub(super) fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    let mut group_idx = 0_usize;
    let mut pat_idx = 0_usize;
    while let Some(RequiredNeedle::AnyOf(group)) = needles.get(group_idx) {
        let Some(needle) = group.get(pat_idx) else {
            return Flag::Lowered;
        };
        let hit = match needle {
            CompiledNeedle::Empty => true,
            CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay.0).is_some(),
            CompiledNeedle::NonAscii => !hay.0.is_ascii(),
            CompiledNeedle::Finder(_, finder) => finder.0.find_iter(hay.0).next().is_some(),
        };
        if hit {
            group_idx += 1;
            pat_idx = 0;
        } else {
            pat_idx += 1;
        }
    }
    Flag::Raised
}

/// Test whether `byte` is set in a 128-bit ASCII bitmask.
#[inline]
const fn ascii_mask_has(mask: WalkAsciiMask, byte: WalkPassAsciiByte) -> Flag {
    if byte.0 >= 128 {
        return Flag::Lowered;
    }
    let word = if (byte.0 >> 6_u8) == 0 {
        mask.0[0]
    } else {
        mask.0[1]
    };
    if (word & (1_u64 << (byte.0 & 63_u8))) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `hay` matches a compiled regex or specialized affix/class fast path.
#[inline]
pub(super) fn regex_is_match(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let hit = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(words) => words.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            matches!(hay.0, [single] if ascii_mask_has(WalkAsciiMask(*mask), WalkPassAsciiByte(*single)) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(data) => {
            let Some(tail) = hay.0.strip_prefix(data.prefix.as_ref()) else {
                return Flag::Lowered;
            };
            tail.len() >= usize::from(data.min_rep)
                && tail.iter().all(|&byte| {
                    ascii_mask_has(WalkAsciiMask(data.class), WalkPassAsciiByte(byte))
                        == Flag::Raised
                })
        }
        CompiledRegex::AnyAsciiOrWords(data) => {
            hay.0.iter().any(|&byte| {
                ascii_mask_has(WalkAsciiMask(data.mask), WalkPassAsciiByte(byte)) == Flag::Raised
            }) || data
                .words
                .iter()
                .any(|word| memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(data) => {
            if hay.0.len() < data.min_len {
                return Flag::Lowered;
            }
            if data.has_first_byte == Flag::Raised
                && hay.0.first().is_some_and(|&byte| {
                    ascii_mask_has(WalkAsciiMask(data.first_byte), WalkPassAsciiByte(byte))
                        == Flag::Lowered
                })
            {
                return Flag::Lowered;
            }
            data.prefixes.iter().any(|prefix| hay.0.starts_with(prefix))
        }
        CompiledRegex::Full(data) => {
            if hay.0.len() < data.min_len {
                return Flag::Lowered;
            }
            if data.has_first_byte == Flag::Raised
                && hay.0.first().is_some_and(|&byte| {
                    ascii_mask_has(WalkAsciiMask(data.first_byte), WalkPassAsciiByte(byte))
                        == Flag::Lowered
                })
            {
                return Flag::Lowered;
            }
            data.regex.0.is_match(hay.0)
        }
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Evaluate a pushed single-slot provider fact test against a materialized `SyntaxValue`.
pub(super) fn check_fact_test(val: &SyntaxValue, test: &CompiledFactTest) -> Flag {
    match &test.expected {
        CompiledFactConst::Number(expected) => match val {
            SyntaxValue::Number(actual) => {
                apply_ord(test.operator, actual.cmp(&Integer::from(*expected)))
            }
            SyntaxValue::Absent
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Flag::Lowered,
        },
        CompiledFactConst::Bytes(expected) => match FactBytes::from(val) {
            FactBytes::Bytes(bytes) => apply_ord(test.operator, bytes.cmp(expected.as_ref())),
            FactBytes::Absent => Flag::Lowered,
        },
        CompiledFactConst::ByteSet(set) => match FactBytes::from(val) {
            FactBytes::Bytes(bytes) => {
                let present = set.iter().any(|word| word.as_ref() == bytes);
                let ok = match test.operator {
                    Comparison::In => present,
                    Comparison::NotIn => !present,
                    Comparison::Equal
                    | Comparison::Unequal
                    | Comparison::Less
                    | Comparison::AtMost
                    | Comparison::Greater
                    | Comparison::AtLeast
                    | Comparison::Matches
                    | Comparison::Excludes
                    | Comparison::StartsWith
                    | Comparison::NotStartsWith
                    | Comparison::EndsWith
                    | Comparison::NotEndsWith
                    | Comparison::Glob
                    | Comparison::NotGlob => false,
                };
                if ok { Flag::Raised } else { Flag::Lowered }
            }
            FactBytes::Absent => Flag::Lowered,
        },
        CompiledFactConst::BytesCi(expected) => match FactBytes::from(val) {
            FactBytes::Bytes(bytes) => {
                let eq = bytes.eq_ignore_ascii_case(expected.as_ref());
                let ok = match test.operator {
                    Comparison::Equal => eq,
                    Comparison::Unequal => !eq,
                    Comparison::Less
                    | Comparison::AtMost
                    | Comparison::Greater
                    | Comparison::AtLeast
                    | Comparison::Matches
                    | Comparison::Excludes
                    | Comparison::In
                    | Comparison::NotIn
                    | Comparison::StartsWith
                    | Comparison::NotStartsWith
                    | Comparison::EndsWith
                    | Comparison::NotEndsWith
                    | Comparison::Glob
                    | Comparison::NotGlob => false,
                };
                if ok { Flag::Raised } else { Flag::Lowered }
            }
            FactBytes::Absent => Flag::Lowered,
        },
        CompiledFactConst::ByteSetCi(set) => match FactBytes::from(val) {
            FactBytes::Bytes(bytes) => {
                let present = set
                    .iter()
                    .any(|word| bytes.eq_ignore_ascii_case(word.as_ref()));
                let ok = match test.operator {
                    Comparison::In => present,
                    Comparison::NotIn => !present,
                    Comparison::Equal
                    | Comparison::Unequal
                    | Comparison::Less
                    | Comparison::AtMost
                    | Comparison::Greater
                    | Comparison::AtLeast
                    | Comparison::Matches
                    | Comparison::Excludes
                    | Comparison::StartsWith
                    | Comparison::NotStartsWith
                    | Comparison::EndsWith
                    | Comparison::NotEndsWith
                    | Comparison::Glob
                    | Comparison::NotGlob => false,
                };
                if ok { Flag::Raised } else { Flag::Lowered }
            }
            FactBytes::Absent => Flag::Lowered,
        },
        CompiledFactConst::Regex(regex) => match FactBytes::from(val) {
            FactBytes::Bytes(bytes) => {
                let hit = regex_is_match(regex, SourceBytes(bytes)) == Flag::Raised;
                let ok = match test.operator {
                    Comparison::Matches | Comparison::Glob => hit,
                    Comparison::Excludes | Comparison::NotGlob => !hit,
                    Comparison::Equal
                    | Comparison::Unequal
                    | Comparison::Less
                    | Comparison::AtMost
                    | Comparison::Greater
                    | Comparison::AtLeast
                    | Comparison::In
                    | Comparison::NotIn
                    | Comparison::StartsWith
                    | Comparison::NotStartsWith
                    | Comparison::EndsWith
                    | Comparison::NotEndsWith => false,
                };
                if ok { Flag::Raised } else { Flag::Lowered }
            }
            FactBytes::Absent => Flag::Lowered,
        },
    }
}

/// O(1) lookup of all clause ordinals indexed under `bytes` in `ExactClauseMap`.
#[inline]
fn exact_clause_map_lookup<'a>(map: &'a ExactClauseMap, bytes: SourceBytes<'_>) -> &'a [ClauseId] {
    if map.map.is_empty() {
        return &[];
    }
    let len = bytes.0.len();
    if len < map.min_len || len > map.max_len {
        return &[];
    }
    if len < 64 && (map.len_mask & (1_u64 << len)) == 0 {
        return &[];
    }
    if let Some(&first) = bytes.0.first()
        && first < 128_u8
        && ascii_mask_has(WalkAsciiMask(map.first_byte), WalkPassAsciiByte(first)) == Flag::Lowered
    {
        return &[];
    }
    if let Some(&last) = bytes.0.last()
        && last < 128_u8
        && ascii_mask_has(WalkAsciiMask(map.last_byte), WalkPassAsciiByte(last)) == Flag::Lowered
    {
        return &[];
    }
    match map.map.get(bytes.0) {
        Some(cids) => cids,
        None => &[],
    }
}

impl BucketCollector<'_> {
    /// Append every clause in `index` whose excluded prefix does NOT match `self.bytes`.
    fn collect_exclude_prefixes(&mut self, index: &ExcludePrefixIndex) {
        if index.entries.is_empty() {
            return;
        }
        let mut matched_lo = 0_u64;
        let mut matched_hi: Vec<ExcludeGroupId> = Vec::with_capacity(0);
        let mut cur = 0_usize;
        for &raw_byte in self.bytes.0 {
            let byte = PrefixByte(raw_byte);
            let Some(node) = index.nodes.get(cur) else {
                break;
            };
            let next = if node.edges.len() <= 8 {
                node.edges
                    .iter()
                    .find_map(|edge| (edge.byte == byte).then_some(edge.target))
            } else {
                match node.edges.binary_search_by_key(&byte, |edge| edge.byte) {
                    Ok(pos) => node.edges.get(pos).map(|edge| edge.target),
                    Err(_) => None,
                }
            };
            let Some(target) = next else {
                break;
            };
            let Ok(next_cur) = usize::try_from(target.0) else {
                break;
            };
            cur = next_cur;
            if let Some(next_node) = index.nodes.get(cur)
                && let ExcludeGroupSlot::Group(group_id) = next_node.group
            {
                if group_id.0 < 64 {
                    matched_lo |= 1_u64 << group_id.0;
                } else {
                    if matched_hi.is_empty() {
                        matched_hi.reserve(MATCHED_HI_INIT_CAP);
                    }
                    matched_hi.push(group_id);
                }
            }
        }
        if matched_hi.len() > 1 {
            matched_hi.sort_unstable();
        }
        for &entry in &index.entries {
            let excluded = if entry.group.0 < 64 {
                (matched_lo & (1_u64 << entry.group.0)) != 0
            } else {
                matched_hi.binary_search(&entry.group).is_ok()
            };
            if !excluded {
                self.out.push(entry.clause);
            }
        }
    }

    /// Evaluate one fused regex chunk against `self.bytes` and append matching clauses.
    fn collect_regex_chunk(&mut self, chunk: &FusedRegexChunk, profile: LineByteProfile) {
        if chunk.needs_ascii_non_ws == Flag::Raised && profile.has_ascii_non_ws == Flag::Lowered {
            return;
        }
        if chunk.needs_digit == Flag::Raised && profile.has_digit == Flag::Lowered {
            return;
        }
        if let ChunkPrefilter::AsciiCaseInsensitive(ac) = &chunk.prefilter
            && !ac.0.is_match(self.bytes.0)
        {
            return;
        }
        if !chunk.set.0.is_match(self.bytes.0) {
            return;
        }
        if chunk.clauses.len() == 1 {
            if let Some(&cid) = chunk.clauses.first() {
                self.out.push(cid);
            }
            return;
        }
        for (pat, &cid) in chunk.patterns.iter().zip(chunk.clauses.iter()) {
            if pat.0.is_match(self.bytes.0) {
                self.out.push(cid);
            }
        }
    }
}

/// Collect all matching clauses in `bucket` for `bytes` and `line_query` into `out` (zero closures).
pub(super) fn collect_fused_bucket_clauses(
    bucket: &FusedBucket,
    live_chunks: LiveChunkList<'_>,
    bytes: SourceBytes<'_>,
    line_query: LineNumberQuery,
    out: &mut Vec<ClauseId>,
) {
    out.extend_from_slice(exact_clause_map_lookup(&bucket.exact, bytes));
    if !bucket.min_len.entries.is_empty() {
        let cap = match u16::try_from(bytes.0.len()) {
            Ok(val) => val,
            Err(_) => u16::MAX,
        };
        let end = bucket
            .min_len
            .entries
            .partition_point(|&(min_len, _)| min_len <= cap);
        if let Some(slice) = bucket.min_len.entries.get(..end) {
            out.extend(slice.iter().map(|&(_, cid)| cid));
        }
    }
    let mut collector = BucketCollector { bytes, out };
    collector.collect_exclude_prefixes(&bucket.exclude_prefixes);
    if let LineNumberQuery::OneBased(line) = line_query
        && let Some(cids) = bucket.exact_line.map.get(&ExactLineKey(line))
    {
        collector.out.extend_from_slice(cids);
    }
    collector.out.extend_from_slice(&bucket.kind_only);
    let has_chunks = match live_chunks {
        LiveChunkList::All => !bucket.regex_chunks.is_empty(),
        LiveChunkList::Precomputed(indices) => !indices.is_empty(),
    };
    if !has_chunks {
        return;
    }
    let mut has_ascii_non_ws = Flag::Lowered;
    let mut has_digit = Flag::Lowered;
    for &byte in bytes.0 {
        if byte.is_ascii_digit() {
            has_digit = Flag::Raised;
            has_ascii_non_ws = Flag::Raised;
            break;
        }
        if byte.is_ascii() && !byte.is_ascii_whitespace() {
            has_ascii_non_ws = Flag::Raised;
        }
    }
    let profile = LineByteProfile {
        has_ascii_non_ws,
        has_digit,
    };
    match live_chunks {
        LiveChunkList::All => {
            for chunk in &bucket.regex_chunks {
                collector.collect_regex_chunk(chunk, profile);
            }
        }
        LiveChunkList::Precomputed(indices) => {
            for &idx in indices {
                if let Some(chunk) = bucket.regex_chunks.get(idx) {
                    collector.collect_regex_chunk(chunk, profile);
                }
            }
        }
    }
}
