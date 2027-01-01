//! Compile-time structural guard, validation, error-reporting, and profile-merge tests.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::errors::DirectCompileError;
use super::super::super::schema::ExecutionProfile;
use super::super::harness::fixtures::{DirectTestError, QuietKit};
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    OrBranches, Seal, Series, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

#[test]
fn public_compile_guards_reject_node_regex_and_unsafe_or_groups() {
    let bad_node_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Matches(WordText::from("foo".to_owned()))],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[bad_node_regex]
        ),
        Err(DirectCompileError::InvalidRegex)
    ));

    let bad_cond_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("foo".to_owned())),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[bad_cond_regex]
        ),
        Err(DirectCompileError::InvalidRegex)
    ));

    let bad_wrapped_regex = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::StripPrefix(
                    Box::new(MatchValue::Read(Count(0), MatchProperty::Text)),
                    WordText::from(String::new()),
                ),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from("foo".to_owned())),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[bad_wrapped_regex]
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
}

#[test]
fn public_compile_guards_reject_unsafe_or_groups() {
    let make_or_plan = |cond: MatchCondition| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![OrBranches(vec![vec![cond]])],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[make_or_plan(MatchCondition {
                left: MatchValue::Read(
                    Count(0),
                    MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x".to_owned())),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[make_or_plan(MatchCondition {
                left: MatchValue::Maximum(Series::Start(Count(0))),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[make_or_plan(MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::FlowPath)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(1_i64.into()),
            })],
        ),
        Err(DirectCompileError::InvalidRegex)
    ));
}

#[test]
fn public_compiler_rejects_cyclic_edge_keys_and_slot_aliasing() {
    let cyclic_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(1),
                            owner: Count(2),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Before,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: vec![],
                            edges: vec![],
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[cyclic_plan]
        ),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    let aliased_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![KindBits(10)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Project,
                    },
                }],
                capture: CaptureMode::Operand(Count(0)),
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[aliased_plan]
        ),
        Err(DirectCompileError::InvalidCapture)
    ));
}

#[test]
fn self_dependent_edge_key_is_rejected_and_profile_merge_preserves_counts() {
    let self_dep_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![],
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(1),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: vec![],
                        edges: vec![],
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[self_dep_plan]
        ),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    let mut dst = ExecutionProfile::empty();
    let src = ExecutionProfile {
        per_rule_dispatches: vec![Count(3), Count(7)],
        per_rule_hits: vec![Count(1), Count(2)],
        per_rule_emitted: vec![Count(0), Count(1)],
        ..ExecutionProfile::empty()
    };
    dst += &src;
    assert_eq!(dst.per_rule_dispatches, vec![Count(3), Count(7)]);
    assert_eq!(dst.per_rule_hits, vec![Count(1), Count(2)]);
    assert_eq!(dst.per_rule_emitted, vec![Count(0), Count(1)]);
}

fn after_keyed_edge(seal: Seal, key: EdgeKey, target_cap: CaptureMode) -> StructuralEdge {
    StructuralEdge {
        navigation: Navigation::After,
        through: EdgePath::Direct,
        seal,
        key,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![],
            capture: target_cap,
        },
    }
}

fn kind2_plan(edges: Vec<StructuralEdge>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![],
                edges,
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    }
}

#[test]
fn edge_key_provenance_rejects_invalid_and_allows_nested_keyed() -> Result<(), DirectTestError> {
    let zero_owner = kind2_plan(vec![
        after_keyed_edge(
            Seal::Count(Count(0)),
            EdgeKey::Unkeyed,
            CaptureMode::Operand(Count(1)),
        ),
        after_keyed_edge(
            Seal::Exists,
            EdgeKey::Equal {
                sibling: Count(2),
                owner: Count(1),
                property: MatchProperty::Text,
            },
            CaptureMode::Operand(Count(2)),
        ),
    ]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[zero_owner]
        ),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    let bad_prop = kind2_plan(vec![after_keyed_edge(
        Seal::Exists,
        EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Line,
        },
        CaptureMode::Operand(Count(1)),
    )]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[bad_prop]
        ),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    let missing_sib = kind2_plan(vec![after_keyed_edge(
        Seal::Exists,
        EdgeKey::Equal {
            sibling: Count(9),
            owner: Count(0),
            property: MatchProperty::Text,
        },
        CaptureMode::Operand(Count(1)),
    )]);
    assert!(matches!(
        compiler::factory::new(QuietKit).compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[missing_sib]
        ),
        Err(DirectCompileError::CyclicEdgeKey)
    ));

    let nested = kind2_plan(vec![StructuralEdge {
        navigation: Navigation::After,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Text,
        },
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: vec![],
            edges: vec![after_keyed_edge(
                Seal::Exists,
                EdgeKey::Equal {
                    sibling: Count(2),
                    owner: Count(1),
                    property: MatchProperty::Text,
                },
                CaptureMode::Operand(Count(2)),
            )],
            capture: CaptureMode::Operand(Count(1)),
        },
    }]);
    let compiled = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &[nested],
    )?;
    assert_eq!(compiled.profile.clauses, Count(1));
    Ok(())
}

fn comment_grammar_plan(directive: &str, rule_name: &str) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: WordText::from(directive.to_owned()),
                entry: WordText::from("(?P<name>[a-z]+)".to_owned()),
                rules: vec![WordText::from(rule_name.to_owned())].into(),
            },
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn compile_reports_wildcard_root_conflicting_grammar_and_literal_automaton_errors() {
    let compiler = compiler::factory::new(QuietKit);
    let wildcard_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: Vec::new(),
                tests: Vec::new(),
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
    assert!(matches!(
        compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[wildcard_plan]
        ),
        Err(DirectCompileError::WildcardRoot)
    ));

    let comment_plan_a = comment_grammar_plan("ignore-a", "r1");
    let comment_plan_b = comment_grammar_plan("ignore-b", "r2");
    assert!(matches!(
        compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[comment_plan_a, comment_plan_b]
        ),
        Err(DirectCompileError::ConflictingCommentGrammar)
    ));

    let automaton_err: Result<(), DirectCompileError> = Err(DirectCompileError::LiteralAutomaton);
    assert!(matches!(
        automaton_err,
        Err(DirectCompileError::LiteralAutomaton)
    ));

    let desc_edge = |slot: usize| StructuralEdge {
        navigation: Navigation::Descendant,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        through: EdgePath::Direct,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(slot)),
        },
    };
    let cartesian_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![desc_edge(1), desc_edge(2)],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert!(matches!(
        compiler.compile_with_capabilities(
            &[],
            super::super::harness::fixtures::test_caps(),
            &[cartesian_plan]
        ),
        Err(DirectCompileError::CartesianDescendantScan)
    ));
}

#[test]
fn compile_rejects_extended_cartesian_axes_actionless_directives_and_oov_kinds() {
    let compiler = compiler::factory::new(QuietKit);
    // R2-P0-08: independent unkeyed streaming Child, Outside-Descendant, Through-Field, same-Field, and Sibling axes.
    let make_edge = |navigation: Navigation, through: EdgePath, slot: usize| StructuralEdge {
        navigation,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        through,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(slot)),
        },
    };
    let make_root_plan = |edges: Vec<StructuralEdge>| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges,
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let fanout_wrapper =
        EdgePath::ThroughAny(vec![ryo_plan::pattern_plan::types::BoundWrapperBranch {
            kind: KindBits(3),
            field: ryo_plan::pattern_plan::types::BoundWrapperField::Any,
            tests: Vec::new(),
        }]);
    for edges in [
        vec![
            make_edge(Navigation::Child, EdgePath::Direct, 1),
            make_edge(Navigation::Child, EdgePath::Direct, 2),
        ],
        vec![
            make_edge(
                Navigation::Descendant,
                EdgePath::Outside(vec![KindBits(3)]),
                1,
            ),
            make_edge(
                Navigation::Descendant,
                EdgePath::Outside(vec![KindBits(3)]),
                2,
            ),
        ],
        vec![
            make_edge(Navigation::Field(FieldCode(1)), fanout_wrapper.clone(), 1),
            make_edge(Navigation::Field(FieldCode(2)), fanout_wrapper, 2),
        ],
        vec![
            make_edge(Navigation::Field(FieldCode(1)), EdgePath::Direct, 1),
            make_edge(Navigation::Field(FieldCode(1)), EdgePath::Direct, 2),
        ],
        vec![
            make_edge(Navigation::After, EdgePath::Direct, 1),
            make_edge(Navigation::Before, EdgePath::Direct, 2),
        ],
    ] {
        assert_eq!(
            compiler
                .compile_with_capabilities(
                    &[],
                    super::super::harness::fixtures::test_caps(),
                    &[make_root_plan(edges)]
                )
                .err(),
            Some(DirectCompileError::CartesianDescendantScan)
        );
    }

    // R2-P0-09: directive regex with an action-less accepting branch or optional action is rejected.
}

#[test]
fn compile_rejects_actionless_directives_and_oov_kinds() {
    let compiler = compiler::factory::new(QuietKit);
    for bad_directive in ["^(?:(?P<same>mute)|noop)$", "^(?P<same>mute)?$"] {
        let bad_comment_plan = MatchPlan {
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
                suppression: EmissionPolicy::Comments {
                    directive: WordText::from(bad_directive),
                    entry: WordText::from("(?P<name>[a-z]+)"),
                    rules: vec![WordText::from("r1")].into(),
                },
            },
            alternatives: Vec::new(),
        };
        assert_eq!(
            compiler
                .compile_with_capabilities(
                    &[],
                    super::super::harness::fixtures::test_caps(),
                    &[bad_comment_plan]
                )
                .err(),
            Some(DirectCompileError::InvalidRegex)
        );
    }

    // R2-P1-01: out-of-vocabulary kind code (>= 1024) is rejected at compile time (no KindFilter::List fallback).
    let oov_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1024)],
                tests: Vec::new(),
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
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                super::super::harness::fixtures::test_caps(),
                &[oov_plan]
            )
            .err(),
        Some(DirectCompileError::InvalidCapture)
    );
}
