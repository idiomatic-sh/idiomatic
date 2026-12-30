//! Wave C (parts 4-6) tests: per-capture filters, tuple stream aggregates, and extended directives.

#![cfg(test)]

use super::super::harness::fixtures::{self as harness, FixtureProvider, QuietKit};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::FileContext;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use std::cell::Cell;

#[test]
fn wave_c4_per_capture_negative_filter_and_distinct_matches() {
    let src = b"best practices and best";
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 23, vec![1, 2]),
            harness::make_leaf_node(2, 0, 0, 10, "foo bar foo"),
            harness::make_leaf_node(2, 0, 11, 22, "foo bar baz"),
        ],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                significance: TokenSignificance::Significant,
                span: harness::span(0, 23),
            },
        )],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let cap_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![KindBits(9)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Capture(WordText::from(
                    "(best(?: practices?)?)",
                ))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Excludes,
                right: MatchValue::Bytes(WordText::from("practices")),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let distinct_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::DistinctMatches(
                    Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    )),
                    WordText::from(r"\S+"),
                ),
                comparison: Comparison::Less,
                right: MatchValue::CountMatches(
                    Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Fact(SyntaxProperty::StaticName),
                    )),
                    WordText::from(r"\S+"),
                ),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits = harness::run_fixture_plans(&provider, &[], &[cap_rule, distinct_rule], "a.txt", src)
        .expect("execute wave c4");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 19, 23), (1, 0, 10)]);
}

fn wave_c5_provider() -> FixtureProvider {
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 21, vec![1]),
            harness::make_node(2, 0, 0, 20, vec![2, 3, 4]),
            harness::make_leaf_node(3, 0, 1, 2, "a"),
            harness::make_leaf_node(3, 0, 3, 4, "a"),
            harness::make_node(2, 0, 5, 18, vec![5]),
            harness::make_leaf_node(3, 0, 6, 7, "a"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

#[test]
fn wave_c5_tuple_stream_aggregates_and_ancestor_child_counts() {
    let src = b"(a a (a)            )";
    let provider = wave_c5_provider();
    let dup_in_scope = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::PriorCountInFile(Box::new(MatchValue::Tuple(vec![
                        MatchValue::Read(Count(1), MatchProperty::Start),
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    ]))),
                    comparison: Comparison::Greater,
                    right: MatchValue::Number(0_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::CountInFile(Box::new(MatchValue::Tuple(vec![
                        MatchValue::Read(Count(1), MatchProperty::Start),
                        MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
                    ]))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(2_i64.into()),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let depth_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::AncestorCount(Count(0), vec![KindBits(2)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::ChildCount(Count(0), vec![KindBits(3)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(1_i64.into()),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let hits =
        harness::run_fixture_plans(&provider, &[], &[dup_in_scope, depth_rule], "a.txt", src)
            .expect("execute wave c5");
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 3, 4), (1, 5, 18)]);
}

fn wave_c6_directives_provider() -> FixtureProvider {
    let comments = vec![
        RawComment {
            span: harness::span(5, 11),
            body: harness::span(7, 11),
        },
        RawComment {
            span: harness::span(12, 22),
            body: harness::span(14, 22),
        },
        RawComment {
            span: harness::span(40, 59),
            body: harness::span(42, 59),
        },
        RawComment {
            span: harness::span(65, 78),
            body: harness::span(67, 78),
        },
    ];
    FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 83, vec![1, 2, 3, 4, 5, 6]),
            harness::make_node(2, 0, 0, 4, Vec::new()),
            harness::make_node(2, 0, 23, 27, Vec::new()),
            harness::make_node(2, 0, 28, 32, Vec::new()),
            harness::make_node(2, 0, 33, 37, Vec::new()),
            harness::make_node(2, 0, 60, 64, Vec::new()),
            harness::make_node(2, 0, 79, 83, Vec::new()),
        ],
        tokens: Vec::new(),
        comments,
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    }
}

fn check_case_folding_static_name() {
    let upper_src = b"SELECT COUNT(*) FROM USERS";
    let other_src = b"SELECT SUM(*) FROM USERS";
    let fold_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("count")),
                }],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let fold_provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 26, vec![1]),
            harness::make_leaf_node(2, 0, 7, 15, "count"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let compiler = compiler::factory::new(QuietKit);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let prog = compiler
        .compile_with_capabilities(&[], caps, std::slice::from_ref(&fold_rule))
        .expect("compile case-folding static_name rule");
    let mut fold_exec = harness::make_exec(&fold_provider);
    let upper_hits = fold_exec
        .execute(
            &prog,
            FileContext::from("q.txt"),
            ByteSlice::from(&upper_src[..]),
        )
        .expect("uppercase static_name")
        .hits;
    assert_eq!(upper_hits.len(), 1);
    assert_eq!((upper_hits[0].start.0, upper_hits[0].end.0), (7, 15));
    assert_eq!(fold_provider.parses.get(), 1);

    let miss_provider = FixtureProvider {
        nodes: Vec::new(),
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let mut miss_exec = harness::make_exec(&miss_provider);
    let miss_hits = miss_exec
        .execute(
            &prog,
            FileContext::from("q2.txt"),
            ByteSlice::from(&other_src[..]),
        )
        .expect("screened-out input")
        .hits;
    assert_eq!(miss_hits, Vec::new());
    assert_eq!(
        miss_provider.parses.get(),
        0,
        "pre-parse CI screen should skip non-matching input when provider declares VerbatimOrBackslashEscaped"
    );
}

#[test]
fn wave_c6_directives_prev_lines_disable_flat_and_case_folding_static_name() {
    let src =
        b"bad0\n# prev\n# lines:+2\nbad3\nbad4\nhit5\n  # disable-flat rule\nbad7\n# enable rule\nhit9";
    let provider = wave_c6_directives_provider();
    let dir_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                rules: Box::new([WordText::from("rule")]),
                directive: WordText::from(
                    r"^(?:(?P<prev>prev)|lines:(?P<lines>[+-]?\d+)|(?:(?P<disable_flat>disable-flat)|(?P<enable>enable))\s+(?P<list>\S+))$",
                ),
                entry: WordText::from(r"(?P<name>\S+)"),
            },
        },
        alternatives: Vec::new(),
    };
    let hits = harness::run_fixture_plans(&provider, &[], &[dir_rule], "a.txt", src)
        .expect("execute wave c6 directives");
    let spans: Vec<(u32, u32)> = hits.iter().map(|hit| (hit.start.0, hit.end.0)).collect();
    assert_eq!(spans, vec![(33, 37), (79, 83)]);
    check_case_folding_static_name();
}
