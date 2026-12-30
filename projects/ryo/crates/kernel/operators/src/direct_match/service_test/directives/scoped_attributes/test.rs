//! F-05 proofs: evaluator-owned scoped attribute suppression precedence, tie breaking, and dormancy.

#![cfg(test)]

use super::super::super::super::concepts::compiler;
use super::super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::harness::fixtures::{self as harness, FixtureProvider, QuietKit};
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, ScopedDirective,
};
use ryo_language::{KindBits, SyntaxAcceptance};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, PolicyRequest, PolicyScope, StructuralMatch,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{DirectiveSupport, ProviderCapabilities};
use std::cell::Cell;

fn suppress_node_plan(argument: &str) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Suppress(PolicyRequest {
                argument: WordText::from(argument.to_owned()),
                owner: PolicyScope::Finding,
            }),
        },
        alternatives: Vec::new(),
    }
}

fn provider_with_directives(
    hit_span: (u32, u32),
    directives: Vec<ScopedDirective>,
) -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 64, vec![1]),
            harness::make_node(2, 1, hit_span.0, hit_span.1, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: directives,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn scoped_attribute_suppression_honors_innermost_span_and_same_span_last_wins() {
    let compiler = compiler::factory::new(QuietKit);
    let prog = compiler
        .compile_with_capabilities(
            &[],
            harness::test_caps(),
            &[suppress_node_plan("target_lint")],
        )
        .expect("compile");
    let source = b"fn outer() { fn inner() { bad_call(); } }                       ";

    // 1. Outer Suppress + inner Deny => inner Deny wins => published.
    let outer_suppress_inner_deny = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(0, 41),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Deny,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
        ],
    );
    let hits =
        harness::run_screened(&outer_suppress_inner_deny, &prog, "a.rs", source).expect("run");
    assert_eq!(hits.len(), 1, "innermost Deny overrides outer Suppress");
    assert_eq!(outer_suppress_inner_deny.directive_calls.get(), 1);

    // 2. Outer Deny + inner Suppress => inner Suppress wins => suppressed.
    let outer_deny_inner_suppress = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(0, 41),
                effect: DirectiveEffect::Deny,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
        ],
    );
    let sup_hits =
        harness::run_screened(&outer_deny_inner_suppress, &prog, "a.rs", source).expect("run");
    assert_eq!(sup_hits.len(), 0, "innermost Suppress overrides outer Deny");

    // 3. Exact same-span tie: LAST directive in source order wins (`rev().min_by_key`).
    let tie_last_deny = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Deny,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
        ],
    );
    assert_eq!(
        harness::run_screened(&tie_last_deny, &prog, "a.rs", source)
            .expect("run")
            .len(),
        1,
        "later same-span Deny must win over earlier Suppress"
    );

    let tie_last_suppress = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Deny,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::Named(String::from("target_lint")),
            },
        ],
    );
    assert_eq!(
        harness::run_screened(&tie_last_suppress, &prog, "a.rs", source)
            .expect("run")
            .len(),
        0,
        "later same-span Suppress must win over earlier Deny"
    );
}

#[test]
fn scoped_attribute_specific_vs_all_warnings_and_comma_targets() {
    let compiler = compiler::factory::new(QuietKit);
    let prog = compiler
        .compile_with_capabilities(
            &[],
            harness::test_caps(),
            &[suppress_node_plan("alpha, beta , gamma")],
        )
        .expect("compile");
    let source = b"fn outer() { fn inner() { bad_call(); } }                       ";

    // 1. Specific(Deny) publishes even when AllWarnings(Suppress) encloses it.
    let deny_beats_all_warnings = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::AllWarnings,
            },
            ScopedDirective {
                scope: harness::span(0, 41),
                effect: DirectiveEffect::Deny,
                target: DirectiveTarget::Named(String::from("beta")),
            },
        ],
    );
    assert_eq!(
        harness::run_screened(&deny_beats_all_warnings, &prog, "a.rs", source)
            .expect("run")
            .len(),
        1,
        "Specific(Deny) must publish even when AllWarnings(Suppress) is present"
    );

    // 2. Specific(Warn) falls back to AllWarnings(Suppress) => suppressed.
    let warn_falls_back_to_all = provider_with_directives(
        (26, 36),
        vec![
            ScopedDirective {
                scope: harness::span(0, 41),
                effect: DirectiveEffect::Suppress,
                target: DirectiveTarget::AllWarnings,
            },
            ScopedDirective {
                scope: harness::span(13, 39),
                effect: DirectiveEffect::Warn,
                target: DirectiveTarget::Named(String::from("gamma")),
            },
        ],
    );
    assert_eq!(
        harness::run_screened(&warn_falls_back_to_all, &prog, "a.rs", source)
            .expect("run")
            .len(),
        0,
        "Specific(Warn) must fall back to AllWarnings(Suppress)"
    );

    // 3. Specific(Absent) falls back to AllWarnings(Suppress) => suppressed; AllWarnings(Warn) => published.
    let all_warn_only = provider_with_directives(
        (26, 36),
        vec![ScopedDirective {
            scope: harness::span(0, 41),
            effect: DirectiveEffect::Warn,
            target: DirectiveTarget::AllWarnings,
        }],
    );
    assert_eq!(
        harness::run_screened(&all_warn_only, &prog, "a.rs", source)
            .expect("run")
            .len(),
        1,
        "AllWarnings(Warn) does not suppress"
    );

    // 4. Trimmed comma-separated target name (`beta`) suppresses via Specific(Suppress).
    let comma_suppress = provider_with_directives(
        (26, 36),
        vec![ScopedDirective {
            scope: harness::span(0, 41),
            effect: DirectiveEffect::Suppress,
            target: DirectiveTarget::Named(String::from("beta")),
        }],
    );
    assert_eq!(
        harness::run_screened(&comma_suppress, &prog, "a.rs", source)
            .expect("run")
            .len(),
        0,
        "comma-separated target list must match trimmed target name"
    );
}

#[test]
fn scoped_attribute_suppression_is_dormant_when_unsupported_or_no_hits() {
    let compiler = compiler::factory::new(QuietKit);
    let unsupported_caps = ProviderCapabilities {
        scoped_directives: DirectiveSupport::Unsupported,
        ..harness::test_caps()
    };
    let prog_unsupported = compiler
        .compile_with_capabilities(&[], unsupported_caps, &[suppress_node_plan("r")])
        .expect("compile");
    let source = b"#[allow(r)]            eval((x));\n";
    let mut provider = harness::sample_provider(SyntaxAcceptance::Accepted);
    provider.scoped_directives.push(ScopedDirective {
        scope: harness::span(0, 33),
        effect: DirectiveEffect::Suppress,
        target: DirectiveTarget::Named(String::from("r")),
    });
    let hits =
        harness::run_screened(&provider, &prog_unsupported, "src/a.rs", source).expect("run");
    assert_eq!(
        hits.len(),
        1,
        "DirectiveSupport::Unsupported must publish unconditionally"
    );
    assert_eq!(
        provider.directive_calls.get(),
        0,
        "DirectiveSupport::Unsupported must NEVER call tree.scoped_directives()"
    );

    // Supported capability + matching rule but ZERO surviving hits => zero directive_calls!
    let prog_supported = compiler
        .compile_with_capabilities(
            &[],
            harness::test_caps(),
            &[harness::eval_call_plan(
                "^src/",
                EmissionPolicy::Suppress(PolicyRequest {
                    argument: WordText::from("r".to_owned()),
                    owner: PolicyScope::Finding,
                }),
            )],
        )
        .expect("compile");
    let no_hit_provider = provider_with_directives(
        (0, 4),
        vec![ScopedDirective {
            scope: harness::span(0, 64),
            effect: DirectiveEffect::Suppress,
            target: DirectiveTarget::Named(String::from("r")),
        }],
    );
    let no_hits = harness::run_screened(&no_hit_provider, &prog_supported, "other/a.rs", source)
        .expect("run");
    assert_eq!(no_hits.len(), 0);
    assert_eq!(
        no_hit_provider.directive_calls.get(),
        0,
        "files with zero surviving attribute-suppressed hits must NEVER call tree.scoped_directives()"
    );
}
