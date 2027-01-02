//! Pure inline `MatchedHits`, needle-gate, and fused-bucket inspection helpers for `walk_pass`.

use crate::direct_match::concepts::binding_root::schema::RootKindCheck;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::vm_fused::schema::FusedBucket;
use crate::direct_match::concepts::vm_ir::schema::{
    ClauseId, CompiledNeedle, RequiredNeedle, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::schema::{DirectProgram, RuleOrdinal};
use ryo_language::{Count, Flag, KindBits};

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
