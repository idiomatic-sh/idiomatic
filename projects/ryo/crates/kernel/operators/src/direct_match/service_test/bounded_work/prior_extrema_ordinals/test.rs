//! Prior-extrema cold-ancestor and token-ordinal bounded-work regression tests.

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::super::fixtures::{self as tree, CountingProvider};
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, Navigation,
    Seal, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

#[test]
fn node_prior_never_loads_intervening_trivia() -> Result<(), DirectTestError> {
    let mut plan = super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    );
    plan.first.root.edges[0].navigation = Navigation::Prior;
    let mut token = plan.clone();
    token.first.root.edges[0].target.element = MatchElement::Token;
    token.first.root.edges[0].target.kinds = vec![KindBits(9)];
    let mut element = token.clone();
    element.first.root.edges[0].target.element = MatchElement::Element;
    element.first.conditions.push(MatchCondition {
        left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
        comparison: Comparison::AtLeast,
        right: MatchValue::Number(0_i64.into()),
    });
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[plan, token, element],
    )?;
    let end = 4097_u32;
    let mut provider = CountingProvider::new(vec![
        harness::make_node(1, 0, 0, end + 1, vec![1, 2]),
        harness::make_leaf_node(2, 0, 0, 1, "z"),
        harness::make_leaf_node(2, 0, end, end + 1, "a"),
    ]);
    provider.tokens = (1..end)
        .map(|idx| {
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(idx, idx + 1),
                    significance: TokenSignificance::Trivia,
                },
            )
        })
        .collect();
    let mut src = vec![b'z'];
    src.resize(4097, b' ');
    src.push(b'a');
    let (hits, counts) = tree::execute_counted(&prog, &provider, "trivia.txt", &src)?;
    assert_eq!(hits.len(), 1);
    assert!(counts.node_calls < 16, "{counts:?}");
    assert_eq!(counts.tokens_returned, 0, "{counts:?}");
    Ok(())
}

/// Eleven parent lists exceed the sibling working set on every descendant.
fn cold_prior_tree() -> (CountingProvider, Vec<u8>) {
    let mut nodes = Vec::new();
    let mut tokens = Vec::new();
    let mut src = Vec::new();
    // The shared byte builder inserts a separator after each payload.
    let end = (11 * 65 + 64) * 2;
    for kind in std::iter::once(1).chain(3..13) {
        let parent = nodes.len();
        let (lo, hi) = tree::push_bytes(&mut src, b"a");
        nodes.push(harness::make_node(
            kind,
            0,
            lo,
            end,
            vec![parent + 1, parent + 2],
        ));
        nodes.push(harness::make_leaf_node(2, 0, lo, hi, "a"));
        for _ in 0_usize..64 {
            let (begin, stop) = tree::push_bytes(&mut src, b" ");
            tokens.push((
                parent,
                SyntaxToken {
                    kind: KindBits(20),
                    field: FieldCode(0),
                    span: harness::span(begin, stop),
                    significance: TokenSignificance::Trivia,
                },
            ));
        }
    }
    let start = nodes.len() + 1;
    nodes.push(harness::make_node(
        13,
        0,
        end - 128,
        end,
        (start..start + 64).collect(),
    ));
    for _ in 0_usize..64 {
        let (begin, stop) = tree::push_bytes(&mut src, b"z");
        nodes.push(harness::make_leaf_node(14, 0, begin, stop, "z"));
    }
    let mut provider = CountingProvider::new(nodes);
    provider.tokens = tokens;
    (provider, src)
}

#[test]
fn prior_extrema_cold_ancestor_lists_do_not_read_ordinal_irrelevant_trivia()
-> Result<(), DirectTestError> {
    let mut plans = Vec::new();
    for kind in 3..14 {
        let mut edge = super::super::super::joins::fixtures::ordered_sibling_plan(
            Comparison::Greater,
            Seal::Exists,
        )
        .first
        .root
        .edges
        .remove(0);
        edge.navigation = Navigation::Prior;
        edge.target.element = MatchElement::Element;
        let container = tree::match_node(1, vec![], vec![], CaptureMode::Local);
        match kind {
            3 => edge
                .target
                .edges
                .push(tree::edge(Navigation::Parent, Seal::Exists, container)),
            4 => edge
                .target
                .edges
                .push(tree::edge(Navigation::Prior, Seal::Exists, container)),
            _ => {
                // A node's field index is independent of lexical trivia even
                // when its query can also match tokens.
                edge.target.tests = vec![StructuralTest::Join {
                    other_slot: Count(0),
                    other_prop: MatchProperty::FieldIndex,
                    self_prop: MatchProperty::FieldIndex,
                    comparison: Comparison::Greater,
                }];
            }
        }
        let inner = tree::match_node(kind, vec![], vec![edge], CaptureMode::Local);
        let ancestor = tree::edge(Navigation::Ancestor, Seal::Exists, inner);
        let mut plan = tree::plan(
            tree::match_node(14, vec![], vec![ancestor], CaptureMode::Project),
            vec![],
        );
        plan.first.conditions.push(MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::FieldIndex),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(0_i64.into()),
        });
        plans.push(plan);
    }
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    let (mut provider, src) = cold_prior_tree();
    let (hits, counts) = tree::execute_counted(&prog, &provider, "cold-prior.txt", &src)?;
    assert_eq!(hits.len(), 0);
    assert!(counts.tokens_calls >= 11, "{counts:?}");
    assert_eq!(counts.tokens_returned, 0, "{counts:?}");
    // A significant token of the wrong kind never demands an ordinal.
    for (_, token) in provider.tokens.iter_mut().step_by(64) {
        token.significance = TokenSignificance::Significant;
    }
    let (mismatched, rejected) =
        tree::execute_counted(&prog, &provider, "wrong-kind-prior.txt", &src)?;
    assert_eq!(mismatched.len(), 0);
    assert!(rejected.tokens_calls >= 11, "{rejected:?}");
    assert_eq!(
        rejected.tokens_returned, rejected.tokens_calls,
        "{rejected:?}"
    );
    // The kind matches, but the source predicate rejects before either
    // the index comparison or nested sibling navigation can run.
    for plan in &mut plans {
        let witness = &mut plan.first.root.edges[0].target.edges[0].target;
        witness.kinds = vec![KindBits(20)];
        witness.tests = vec![
            StructuralTest::ExcludeSourceOneOf(vec![WordText::from(" ".to_owned())]),
            StructuralTest::Join {
                other_slot: Count(0),
                other_prop: MatchProperty::FieldIndex,
                self_prop: MatchProperty::FieldIndex,
                comparison: Comparison::Greater,
            },
        ];
        witness.edges = vec![tree::edge(
            Navigation::Prior,
            Seal::Exists,
            tree::match_node(2, vec![], vec![], CaptureMode::Local),
        )];
    }
    let nested = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    let (failed, filtered) = tree::execute_counted(&nested, &provider, "nested-prior.txt", &src)?;
    assert_eq!(failed.len(), 0);
    assert!(filtered.tokens_calls >= 11, "{filtered:?}");
    assert_eq!(
        filtered.tokens_returned, filtered.tokens_calls,
        "{filtered:?}"
    );
    Ok(())
}

#[test]
fn prior_extrema_live_ancestor_ordinals_resolve_once_per_parent() -> Result<(), DirectTestError> {
    let mut plans = Vec::new();
    for kind in 3..14 {
        let mut edge = super::super::super::joins::fixtures::ordered_sibling_plan(
            Comparison::Greater,
            Seal::Exists,
        )
        .first
        .root
        .edges
        .remove(0);
        edge.navigation = Navigation::Prior;
        edge.target.element = MatchElement::Token;
        edge.target.kinds = vec![KindBits(20)];
        edge.target.tests = vec![StructuralTest::Join {
            other_slot: Count(0),
            other_prop: MatchProperty::FieldIndex,
            self_prop: MatchProperty::FieldIndex,
            comparison: Comparison::Equal,
        }];
        let inner = tree::match_node(kind, vec![], vec![edge], CaptureMode::Local);
        let ancestor = tree::edge(Navigation::Ancestor, Seal::Exists, inner);
        plans.push(tree::plan(
            tree::match_node(14, vec![], vec![ancestor], CaptureMode::Project),
            vec![],
        ));
    }
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &plans,
    )?;
    let (mut provider, src) = cold_prior_tree();
    // Each descendant is the sole child of a wrapper, so the actual
    // ordinal on both sides of every comparison is zero.
    let first_leaf = provider.nodes.len() - 64;
    for idx in first_leaf..first_leaf + 64 {
        let leaf = provider.nodes[idx].facts;
        let child = provider.nodes.len();
        provider.nodes.push(harness::make_leaf_node(
            14,
            0,
            leaf.span.start.0,
            leaf.span.end.0,
            "z",
        ));
        provider.nodes[idx] =
            harness::make_node(15, 0, leaf.span.start.0, leaf.span.end.0, vec![child]);
    }
    for (_, token) in provider.tokens.iter_mut().step_by(64) {
        token.significance = TokenSignificance::Significant;
    }
    let (hits, counts) = tree::execute_counted(&prog, &provider, "ordinal-prior.txt", &src)?;
    let mut by_rule = [0_usize; 11];
    for hit in &hits {
        by_rule[hit.rule.0] += 1;
    }
    assert_eq!(by_rule, [64; 11], "{counts:?}");
    // One significant token per request, with at most one full ordinal read
    // for each enclosing owner throughout all 64 descendant probes.
    assert!(
        counts.tokens_returned <= counts.tokens_calls + 11 * 63,
        "{counts:?}"
    );
    Ok(())
}

#[test]
fn prior_extrema_shared_depth_uses_the_actual_token_owner() -> Result<(), DirectTestError> {
    let mut prior = super::super::super::joins::fixtures::ordered_sibling_plan(
        Comparison::Greater,
        Seal::Exists,
    )
    .first
    .root
    .edges
    .remove(0);
    prior.navigation = Navigation::Prior;
    prior.target.element = MatchElement::Token;
    prior.target.kinds = vec![KindBits(20)];
    prior.target.tests = vec![StructuralTest::Join {
        other_slot: Count(0),
        other_prop: MatchProperty::FieldIndex,
        self_prop: MatchProperty::FieldIndex,
        comparison: Comparison::Equal,
    }];
    let child = tree::match_node(3, vec![], vec![prior], CaptureMode::Local);
    let member = tree::match_node(
        2,
        vec![],
        vec![tree::edge(Navigation::Child, Seal::Exists, child)],
        CaptureMode::Local,
    );
    let enclosing = tree::match_node(
        1,
        vec![],
        vec![tree::edge(
            Navigation::Child,
            Seal::Count(Count(11)),
            member,
        )],
        CaptureMode::Local,
    );
    let ancestor = tree::edge(Navigation::Ancestor, Seal::Count(Count(1)), enclosing);
    let plan = tree::plan(
        tree::match_node(4, vec![], vec![ancestor], CaptureMode::Project),
        vec![],
    );
    let prog = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[plan],
    )?;
    let mut nodes = vec![harness::make_node(1, 0, 0, 11 * 65 + 64, Vec::new())];
    let mut tokens = Vec::new();
    let mut src = Vec::new();
    for part in 0..11 {
        let parent = nodes.len();
        nodes[0].children.push(parent);
        let start = part * 65;
        nodes.push(harness::make_node(
            2,
            0,
            start,
            start + 65,
            vec![parent + 1],
        ));
        for i in 0..64 {
            tokens.push((
                parent,
                SyntaxToken {
                    kind: KindBits(20),
                    field: FieldCode(0),
                    span: harness::span(start + i, start + i + 1),
                    significance: if i == 0 {
                        TokenSignificance::Significant
                    } else {
                        TokenSignificance::Trivia
                    },
                },
            ));
            src.push(if i == 0 { b'x' } else { b' ' });
        }
        nodes.push(harness::make_leaf_node(3, 0, start + 64, start + 65, "c"));
        src.push(b'c');
    }
    for i in 0..64 {
        let wrapper = nodes.len();
        nodes[0].children.push(wrapper);
        let start = 11 * 65 + i;
        nodes.push(harness::make_node(
            5,
            0,
            start,
            start + 1,
            vec![wrapper + 1],
        ));
        nodes.push(harness::make_leaf_node(4, 0, start, start + 1, "r"));
        src.push(b'r');
    }
    let mut provider = CountingProvider::new(nodes);
    provider.tokens = tokens;
    let (hits, counts) = tree::execute_counted(&prog, &provider, "lateral-prior.txt", &src)?;
    assert_eq!(hits.len(), 64, "{counts:?}");
    assert!(
        counts.tokens_returned <= counts.tokens_calls + 11 * 63,
        "{counts:?}"
    );
    Ok(())
}
