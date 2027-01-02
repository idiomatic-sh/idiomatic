//! Unit proofs for `EvaluatorService`.

use super::factory;
use super::interface::EvaluatorServicePort;
use super::schema::{GovernedHit, HitAnchor, PublishedHit};
use super::service::EvaluatorService;
use super::types::{EvalByteBuf, OutState};
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::program_ir::schema::{
    CompiledTupleSet, ConditionMeta, ConditionRegex,
};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::{CompiledCondition, DirectHit, NodeIdentity, RuleOrdinal};
use instrumentation::Off;
use ryo_language::{Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::{Comparison, MatchCondition, MatchValue};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

fn count_logical_lines(bytes: SourceBytes<'_>) -> Count {
    let mut lines = 0_usize;
    let mut next_allowed = 0_usize;
    if bytes.0.is_empty() {
        return Count(0);
    }
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes.0) {
        if pos < next_allowed {
            continue;
        }
        lines = lines.saturating_add(1);
        next_allowed = if bytes.0.get(pos) == Some(&b'\r') && bytes.0.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
    }
    if matches!(bytes.0.last(), Some(b'\n' | b'\r')) {
        Count(lines)
    } else {
        Count(lines.saturating_add(1))
    }
}

fn check(subject: &impl EvaluatorServicePort) {
    assert_eq!(
        subject.file_guards_hold(&[], &[], "src/sample.src".into()),
        Flag::Raised
    );
}

#[test]
fn evaluator_accepts_empty_file_guards() {
    let reach = flow_reachability::factory::new(Off);
    let subject = factory::new(reach, Off);
    check(&subject);
}

#[test]
fn count_logical_lines_matches_stage_one_line_start_semantics() {
    assert_eq!(
        count_logical_lines(SourceBytes(b"")).0,
        0,
        "empty file has 0 lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x")).0,
        1,
        "single line without newline"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\n")).0,
        1,
        "single line with trailing LF"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\r\n")).0,
        1,
        "single line with trailing CRLF"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\r")).0,
        1,
        "single line with trailing CR"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"x\ry")).0,
        2,
        "CR separates two lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"a\nb\n")).0,
        2,
        "two LF lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"a\r\nb\r\nc")).0,
        3,
        "three CRLF lines"
    );
    assert_eq!(
        count_logical_lines(SourceBytes(b"\n")).0,
        1,
        "bare LF is one empty line"
    );
}

fn lower_concat_eq_guard(lhs: &str, rhs: &str, expected: &str) -> CompiledCondition {
    CompiledCondition {
        condition: MatchCondition {
            left: MatchValue::Lower(Box::new(MatchValue::Concat(
                Box::new(MatchValue::Bytes(WordText::from(lhs))),
                Box::new(MatchValue::Bytes(WordText::from(rhs))),
            ))),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from(expected)),
        },
        reads: Box::new([]),
        regex: ConditionRegex::None,
        expr_regexes: Box::new([]),
        tuple_set: CompiledTupleSet::None,
        meta: ConditionMeta {
            has_window: Flag::Lowered,
            has_group_win: Flag::Lowered,
            has_file_stream: Flag::Lowered,
            needs_lines: Flag::Lowered,
            has_child_counts: Flag::Lowered,
            op_slots: Box::new([]),
        },
    }
}

#[test]
fn scratch_lower_handles_multibyte_utf8_boundaries_and_invalid_utf8_parity() {
    let reach = flow_reachability::factory::new(Off);
    let subject = factory::new(reach, Off);
    for (lhs, rhs, expected) in [
        ("É", "€", "é€"),
        ("É", "AÜ", "éaü"),
        ("K", "€", "k€"),
        ("ÄÖ", "Üß", "äöüß"),
    ] {
        let guard = lower_concat_eq_guard(lhs, rhs, expected);
        assert_eq!(
            subject.file_guards_hold(&[guard], &[], "src/unicode.src".into()),
            Flag::Raised,
            "lower(concat({lhs:?}, {rhs:?})) must equal {expected:?}"
        );
    }
    for sample in [
        "É€".as_bytes(),
        "ÉAÜ".as_bytes(),
        "K€".as_bytes(),
        b"A\xC3\x89\xFF",
        b"\xFFZ\xC3\x89",
    ] {
        assert_eq!(
            EvaluatorService::<(), ()>::lower_scratch_for_test(SourceBytes(sample)).ok(),
            EvaluatorService::<(), ()>::lower_borrowed_for_test(SourceBytes(sample)).ok(),
            "Scratch and Borrowed lower_val must match byte-for-byte for {sample:?}"
        );
    }
    assert_eq!(
        EvaluatorService::<(), ()>::lower_scratch_for_test(SourceBytes(b"A\xC3\x89\xFF")).ok(),
        Some(EvalByteBuf(b"a\xC3\x89\xFF".to_vec())),
        "invalid UTF-8 falls back to ASCII-only lowercase"
    );
}

#[test]
fn rewind_pool_hysteresis_avoids_thrashing_and_bounds_spikes() {
    let head_room = Count(64);
    let mut pool: Vec<u32> = Vec::with_capacity(256);
    pool.resize(128, 1);
    EvaluatorService::<(), ()>::rewind_pool_for_test(&mut pool, Count(64), head_room);
    assert_eq!(pool.len(), 64);
    assert_eq!(
        pool.capacity(),
        256,
        "mark=64 with cap=256 (== 2*(64+64)) must not thrash back to 64"
    );

    pool.reserve(512);
    assert!(pool.capacity() > 256);
    EvaluatorService::<(), ()>::rewind_pool_for_test(&mut pool, Count(64), head_room);
    assert_eq!(pool.len(), 64);
    assert!(
        pool.capacity() <= 256,
        "capacity spike at mark=64 must shrink to bounded retain cap"
    );

    let mut large_pool: Vec<u32> = Vec::with_capacity(512);
    large_pool.resize(300, 2);
    EvaluatorService::<(), ()>::rewind_pool_for_test(&mut large_pool, Count(200), head_room);
    assert_eq!(large_pool.len(), 200);
    assert_eq!(
        large_pool.capacity(),
        512,
        "mark=200 with cap=512 (<= 2*(200+64)) must not thrash"
    );

    large_pool.reserve(1024);
    assert!(large_pool.capacity() > 528);
    EvaluatorService::<(), ()>::rewind_pool_for_test(&mut large_pool, Count(200), head_room);
    assert_eq!(large_pool.len(), 200);
    assert!(
        large_pool.capacity() <= 528,
        "capacity spike at mark>64 must shrink relative to mark"
    );
}

#[test]
fn dedup_governed_in_place_preserves_clause_and_published() {
    let mut out: OutState<u32> = OutState::empty();
    let pub_hit = PublishedHit {
        hit: DirectHit {
            rule: RuleOrdinal(1),
            id: NodeIdentity {
                start: Offset(10),
                end: Offset(20),
                kind: KindBits(1),
            },
            start: Offset(10),
            end: Offset(20),
        },
        anchor: HitAnchor::Node(100),
    };
    out.published.push(pub_hit);

    let gov_dup = GovernedHit {
        published: PublishedHit {
            hit: DirectHit {
                rule: RuleOrdinal(2),
                id: NodeIdentity {
                    start: Offset(30),
                    end: Offset(40),
                    kind: KindBits(2),
                },
                start: Offset(30),
                end: Offset(40),
            },
            anchor: HitAnchor::Node(200),
        },
        clause: ClauseId(7),
    };
    let gov_other = GovernedHit {
        published: PublishedHit {
            hit: DirectHit {
                rule: RuleOrdinal(3),
                id: NodeIdentity {
                    start: Offset(50),
                    end: Offset(60),
                    kind: KindBits(3),
                },
                start: Offset(50),
                end: Offset(60),
            },
            anchor: HitAnchor::Node(300),
        },
        clause: ClauseId(11),
    };
    out.governed.push(gov_other);
    out.governed.push(gov_dup);
    out.governed.push(gov_dup);

    out.dedup_governed_for_test();

    assert_eq!(
        out.published.len(),
        1,
        "out.published must remain untouched"
    );
    assert_eq!(
        out.published.first().map(|entry| entry.hit),
        Some(pub_hit.hit)
    );
    assert_eq!(out.governed.len(), 2, "duplicate governed hit removed");
    assert_eq!(
        out.governed.first().map(|entry| entry.clause),
        Some(ClauseId(7))
    );
    assert_eq!(
        out.governed.get(1).map(|entry| entry.clause),
        Some(ClauseId(11))
    );
}
