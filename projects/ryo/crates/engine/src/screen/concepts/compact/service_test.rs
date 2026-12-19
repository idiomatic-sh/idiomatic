//! Tests for witness compaction, invalid-pattern elimination, lazy edges, and syntax classification.
use super::interface::CompactServicePort;
use super::types::LazyEdges;
use crate::screen::concepts::compile::constants::NEED_ANY;
use crate::screen::concepts::compile::types::{
    DomainId, FactSlot, NeedId, PatternSlot, ReachMode, ScreenDomain, ScreenNeed, StepDirection,
    SyntaxOnlyFlag, WitnessProgram,
};
use crate::screen::concepts::word_patterns::types::{CompiledOutcome, CompiledPattern};
use instrumentation::Off;
use ryo_tree::tree_read::types::KindBits;

#[test]
fn refused_invalid_pattern_compacts_to_need_any() {
    check(&super::factory::new(Off));
}
fn check(service: &impl CompactServicePort) {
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

    let expected = vec![NEED_ANY];
    assert_ne!(program.roots, expected);
    service.compact(&mut program, &[]);
    assert_eq!(program.roots, expected);
    assert_eq!(
        program.roots.first().copied(),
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
            left: crate::screen::concepts::compile::constants::DOMAIN_ANY,
            right: DomainId(3_usize),
        },
        ScreenDomain::Children(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DomainId(5_usize),
            right: crate::screen::concepts::compile::constants::DOMAIN_ANY,
        },
    ];
    let edges = LazyEdges::from(domains.as_slice()).0;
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

fn root_domain(program: &WitnessProgram, ordinal: usize) -> DomainId {
    let root = program.roots.get(ordinal).expect("retained root");
    let Some(ScreenNeed::Some(domain)) = program.needs.get(root.0) else {
        panic!("root must identify a domain")
    };
    *domain
}

#[test]
fn compaction_keeps_both_directions_reachable() {
    let domains = vec![
        ScreenDomain::Any,
        ScreenDomain::Empty,
        ScreenDomain::HasParent,
        ScreenDomain::Parents(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DomainId(2),
            right: DomainId(3_usize),
        },
        ScreenDomain::Children(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DomainId(5_usize),
            right: DomainId(2),
        },
    ];
    let mut program = WitnessProgram::empty();
    program.domains = domains;
    program
        .needs
        .extend([ScreenNeed::Some(DomainId(4)), ScreenNeed::Some(DomainId(6))]);
    program.roots.extend([NeedId(2), NeedId(3)]);
    super::factory::new(Off).compact(&mut program, &[]);
    let edges = &program.edges;
    let to_child = edges.get(root_domain(&program, 0).0).and_then(|item| *item);
    assert!(
        to_child.is_some_and(
            |edge| edge.direction == StepDirection::ToChild && edge.reach == ReachMode::Direct
        ),
        "Both(HasParent, Parents(target)) must compile into a ToChild lazy edge"
    );
    let to_parent = edges.get(root_domain(&program, 1).0).and_then(|item| *item);
    assert!(
        to_parent.is_some_and(
            |edge| edge.direction == StepDirection::ToParent && edge.reach == ReachMode::Direct
        ),
        "Both(Children(target), HasParent) must compile into a ToParent lazy edge"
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
    let mut program = WitnessProgram::empty();
    program.domains = domains;
    program
        .needs
        .extend([ScreenNeed::Some(DomainId(3)), ScreenNeed::Some(DomainId(4))]);
    program.roots.extend([NeedId(2), NeedId(3)]);
    super::factory::new(Off).compact(&mut program, &[]);
    let parent = root_domain(&program, 0);
    let shape = root_domain(&program, 1);
    let Some(ScreenDomain::Parents(fact)) = program.domains.get(parent.0) else {
        panic!("retained parents")
    };
    assert!(matches!(
        program.domains.get(fact.0),
        Some(ScreenDomain::Fact { .. })
    ));
    assert_eq!(program.domains.get(shape.0), Some(&ScreenDomain::HasParent));
    let flags = &program.syntax_only;
    assert_eq!(
        flags.get(fact.0).copied(),
        Some(SyntaxOnlyFlag::ReadsFacts),
        "fact domain must be classified as reading facts"
    );
    assert_eq!(
        flags.get(parent.0).copied(),
        Some(SyntaxOnlyFlag::ReadsFacts),
        "parents over a fact domain must inherit ReadsFacts"
    );
    assert_eq!(
        flags.get(shape.0).copied(),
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
        .push(ScreenDomain::Kind(KindBits::from(7_u16)));
    let kind_b = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(7_u16)));
    let need_a = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_a));
    let need_b = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_b));
    program.roots.push(need_a);
    program.roots.push(need_b);

    super::factory::new(Off).compact(&mut program, &[]);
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

#[test]
fn compact_factors_common_conjuncts_from_disjunction() {
    let mut program = WitnessProgram::empty();
    let kind_a = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let kind_b = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let kind_c = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(3_u16)));

    let need_a = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_a));
    let need_b = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_b));
    let need_c = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Some(kind_c));
    let ab = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Both {
        left: need_a,
        right: need_b,
    });
    let ac = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Both {
        left: need_a,
        right: need_c,
    });
    let factored = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Either {
        left: ab,
        right: ac,
    });
    let absorbed = NeedId(program.needs.len());
    program.needs.push(ScreenNeed::Either {
        left: need_a,
        right: ab,
    });
    program.roots.push(factored);
    program.roots.push(absorbed);

    super::factory::new(Off).compact(&mut program, &[]);
    let factored_root = *program.roots.first().expect("factored root");
    assert!(
        matches!(
            program.needs.get(factored_root.0),
            Some(ScreenNeed::Both { .. })
        ),
        "(A & B) | (A & C) must factor out common A into Both(A, Either(B, C))"
    );
    let absorbed_root = *program.roots.get(1_usize).expect("absorbed root");
    assert!(
        matches!(
            program.needs.get(absorbed_root.0),
            Some(ScreenNeed::Some(dom)) if matches!(program.domains.get(dom.0), Some(ScreenDomain::Kind(kind)) if *kind == KindBits::from(1_u16))
        ),
        "A | (A & B) must simplify by absorption to A"
    );
}

#[test]
fn compile_lazy_edges_recognizes_transitive_ancestor_and_descendant_intersections() {
    let domains = vec![
        ScreenDomain::Any,
        ScreenDomain::Empty,
        ScreenDomain::HasParent,
        ScreenDomain::Ancestors(DomainId(2_usize)),
        ScreenDomain::Both {
            left: crate::screen::concepts::compile::constants::DOMAIN_ANY,
            right: DomainId(3_usize),
        },
        ScreenDomain::Descendants(DomainId(2_usize)),
        ScreenDomain::Both {
            left: DomainId(5_usize),
            right: crate::screen::concepts::compile::constants::DOMAIN_ANY,
        },
    ];
    let edges = LazyEdges::from(domains.as_slice()).0;
    let to_child = edges.get(4_usize).and_then(|item| *item);
    assert!(
        to_child.is_some_and(|edge| {
            edge.direction == StepDirection::ToChild && edge.reach == ReachMode::Transitive
        }),
        "Both(Any, Ancestors(target)) must compile into a transitive ToChild lazy edge"
    );
    let to_parent = edges.get(6_usize).and_then(|item| *item);
    assert!(
        to_parent.is_some_and(|edge| {
            edge.direction == StepDirection::ToParent && edge.reach == ReachMode::Transitive
        }),
        "Both(Descendants(target), Any) must compile into a transitive ToParent lazy edge"
    );
}
