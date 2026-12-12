//! Unit tests for `run::concepts::prefix_union::service` prescreening and short-circuiting.

use super::service::prescreen_union_matchers;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PatternKindDispatch, PrefixCondition, PrefixDedup, PrefixFingerprint,
    PrefixMatcher, PrefixMatcherId, SyntaxPrefixProgram, UnionBranch,
};
use crate::run::concepts::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHitOffset, PrefixScratch,
};
use ryo_tree::Presence;

#[test]
fn prescreen_union_settles_empty_and_propagates_fallback() {
    let single = |kind: u64| PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::from([LiteralWord(kind)]),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Absent,
            needs_text: Presence::Absent,
            needs_span: Presence::Absent,
        },
    };
    let program = SyntaxPrefixProgram {
        fingerprint: PrefixFingerprint(1),
        kind_words_snapshot: Box::new([]),
        kind_offsets: Box::new([]),
        kind_entries: Box::new([]),
        pattern_dispatch: PatternKindDispatch::default(),
        predicates: Box::new([]),
        texts: Box::new([]),
        matchers: Box::from([
            single(10),
            single(20),
            PrefixMatcher {
                relation: 0.into(),
                edges_relation: None,
                plan: MatcherPlan::Union(Box::from([
                    UnionBranch {
                        matcher: PrefixMatcherId(0),
                        output: Box::new([]),
                        dedup: PrefixDedup::None,
                    },
                    UnionBranch {
                        matcher: PrefixMatcherId(1),
                        output: Box::new([]),
                        dedup: PrefixDedup::None,
                    },
                ])),
            },
        ]),
        node_to_binding: Box::new([]),
        node_to_matcher: Box::new([]),
    };
    let mk = |status: MatcherEvalStatus| MatcherFileState {
        epoch: PrefixEpoch(1),
        status,
        hit_start: PrefixHitOffset(0),
        hit_end: PrefixHitOffset(0),
    };
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(1),
        states: vec![
            mk(MatcherEvalStatus::EmptyOwn),
            mk(MatcherEvalStatus::EmptyOwn),
            mk(MatcherEvalStatus::PendingOwn),
        ],
        union_active: vec![PrefixMatcherId(2)],
        ..PrefixScratch::default()
    };
    prescreen_union_matchers(&program, &mut scratch);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::EmptyOwn);

    scratch.states[1].status = MatcherEvalStatus::Fallback;
    scratch.states[2].status = MatcherEvalStatus::PendingOwn;
    scratch.union_active.push(PrefixMatcherId(2));
    prescreen_union_matchers(&program, &mut scratch);
    assert_eq!(scratch.states[2].status, MatcherEvalStatus::Fallback);
}
