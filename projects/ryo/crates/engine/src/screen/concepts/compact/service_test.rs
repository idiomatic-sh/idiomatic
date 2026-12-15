//! Tests for witness compaction, invalid-pattern elimination, lazy edges, and syntax classification.

use super::service::{compact_and_optimize, compile_lazy_edges, compute_syntax_only};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, FactSlot, NEED_ANY, NeedId, PatternSlot, ReachMode, ScreenDomain,
    ScreenNeed, StepDirection, SyntaxOnlyFlag, WitnessProgram,
};
use crate::screen::concepts::patterns::types::{CompiledOutcome, CompiledPattern};

#[test]
fn refused_invalid_pattern_compacts_to_need_any() {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    state.patterns.push(CompiledPattern {
        outcome: CompiledOutcome::Refused,
    });
    let invalid = NeedId(state.needs.len());
    state
        .needs
        .push(ScreenNeed::InvalidPattern(PatternSlot(0_usize)));
    state.roots.push(invalid);

    compact_and_optimize(state, &[]);
    assert_eq!(
        state.roots.first().copied(),
        Some(NEED_ANY),
        "refused pattern sentinel must compact to NEED_ANY so both polarities stay possible"
    );
}

#[test]
fn compile_lazy_edges_recognizes_parent_and_child_intersections() {
    let domains = vec![
        ScreenDomain::Any,
        ScreenDomain::Empty,
        ScreenDomain::HasParent,
        ScreenDomain::Parents(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DOMAIN_ANY,
            right: DomainId(3_usize),
        },
        ScreenDomain::Children(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DomainId(5_usize),
            right: DOMAIN_ANY,
        },
    ];
    let edges = compile_lazy_edges(&domains);
    let to_child = edges.get(4_usize).and_then(|item| *item);
    assert!(
        to_child.is_some_and(
            |edge| edge.direction == StepDirection::ToChild && edge.reach == ReachMode::Direct
        ),
        "Both(Any, Parents(target)) must compile into a ToChild lazy edge"
    );
    let to_parent = edges.get(6_usize).and_then(|item| *item);
    assert!(
        to_parent.is_some_and(
            |edge| edge.direction == StepDirection::ToParent && edge.reach == ReachMode::Direct
        ),
        "Both(Children(target), Any) must compile into a ToParent lazy edge"
    );
}

#[test]
fn compute_syntax_only_propagates_fact_reads_through_combinators() {
    let domains = vec![
        ScreenDomain::Any,
        ScreenDomain::Empty,
        ScreenDomain::Fact {
            slot: FactSlot(0_usize),
            filter: None,
        },
        ScreenDomain::Parents(DomainId(2_usize)),
        ScreenDomain::HasParent,
    ];
    let flags = compute_syntax_only(&domains);
    assert_eq!(
        flags.get(2_usize).copied(),
        Some(SyntaxOnlyFlag::ReadsFacts),
        "fact domain must be classified as reading facts"
    );
    assert_eq!(
        flags.get(3_usize).copied(),
        Some(SyntaxOnlyFlag::ReadsFacts),
        "parents over a fact domain must inherit ReadsFacts"
    );
    assert_eq!(
        flags.get(4_usize).copied(),
        Some(SyntaxOnlyFlag::SyntaxOnly),
        "HasParent must remain SyntaxOnly"
    );
}

#[test]
fn compact_hash_conses_identical_domains_and_needs() {
    let mut program = WitnessProgram::empty();
    let kind_a = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(ryo_tree::tree_read::types::KindBits::from(7_u16)));
    let kind_b = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(ryo_tree::tree_read::types::KindBits::from(7_u16)));
    let need_a = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_a));
    let need_b = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_b));
    program.roots.push(need_a);
    program.roots.push(need_b);

    compact_and_optimize(&mut program, &[]);
    assert_eq!(
        program.roots.first().copied(),
        program.roots.get(1_usize).copied(),
        "identical reachable ScreenNeed trees must hash-cons to a single NeedId"
    );
    assert_eq!(
        program.domains.len(),
        3_usize,
        "Any, Empty, and one deduplicated Kind domain should remain"
    );
}
