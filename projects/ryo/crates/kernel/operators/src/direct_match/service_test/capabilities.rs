//! Compile-time provider capability and multi-valued field Cartesian-guard tests.

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::errors::DirectCompileError;
use super::harness::QuietKit;
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

fn make_two_fields_plan(key1: EdgeKey, key2: EdgeKey) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(1)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: key1,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(2)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: key2,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(4)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn compile_enforces_distinct_multi_valued_fields_cartesian_guard() {
    let compiler = compiler::factory::new(QuietKit);

    // 1. Positive: singleton fields (`lhs` + `rhs`) are accepted without keys.
    let singleton_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                singleton_caps,
                &[make_two_fields_plan(EdgeKey::Unkeyed, EdgeKey::Unkeyed)],
            )
            .is_ok(),
        "distinct singleton fields must remain accepted"
    );

    // 2. Negative: DIFFERENT unkeyed multi-valued fields (e.g. dict Keys x Values) are rejected.
    let multi_fields = MultiValuedFields::EMPTY
        .with(FieldCode(1))
        .with(FieldCode(2));
    let multi_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: multi_fields,
    };
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                multi_caps,
                &[make_two_fields_plan(EdgeKey::Unkeyed, EdgeKey::Unkeyed)],
            )
            .err(),
        Some(DirectCompileError::CartesianDescendantScan),
        "distinct unkeyed multi-valued fields must be rejected at compile time"
    );

    // 3. Positive: keyed multi-valued fields are accepted.
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                multi_caps,
                &[make_two_fields_plan(
                    EdgeKey::Unkeyed,
                    EdgeKey::Equal {
                        sibling: Count(2),
                        owner: Count(1),
                        property: MatchProperty::Fact(SyntaxProperty::StaticName),
                    },
                )],
            )
            .is_ok(),
        "keyed multi-valued fields must be accepted"
    );
}

#[test]
fn compile_rejects_unsupported_syntax_properties_against_provider_capabilities() {
    let compiler = compiler::factory::new(QuietKit);
    let mask = SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName);
    let caps = ProviderCapabilities {
        supported_properties: mask,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };

    // 1. Supported property compiles cleanly.
    let supported_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("ok")),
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
    let program = compiler
        .compile_with_capabilities(&[], caps, &[supported_plan])
        .expect("supported property must compile");
    assert_eq!(program.body.clauses.len(), 1);

    // 2. Unsupported property in structural fact test is rejected with `UnsupportedProperty`.
    let unsupported_fact_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::NumericValue,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Number(1_i64.into()),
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
    assert_eq!(
        compiler
            .compile_with_capabilities(&[], caps, &[unsupported_fact_plan])
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::NumericValue
        ))
    );

    // 3. Unsupported property in condition is rejected with `UnsupportedProperty`.
    let unsupported_cond_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0_i64.into()),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert_eq!(
        compiler
            .compile_with_capabilities(&[], caps, &[unsupported_cond_plan])
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::BindingReads
        ))
    );
}

#[test]
fn compile_enforces_named_multi_valued_wrapper_cartesian_guard() {
    use ryo_plan::pattern_plan::types::{Wrapper, WrapperBranch, WrapperField};

    // R4-P0-04: Independent captured traversals through multi-valued named wrappers (`list.elts`)
    // must be rejected at physical compile time for both `EdgePath::Through` and `EdgePath::ThroughAny`.
    let compiler = compiler::factory::new(QuietKit);
    let make_wrapper_plan = |path: EdgePath| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(1)),
                        through: path.clone(),
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(4)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(2)),
                        through: path,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(4)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let multi_wrapper_caps = ProviderCapabilities {
        multi_valued_fields: MultiValuedFields::EMPTY.with(FieldCode(9)),
        ..super::harness::test_caps()
    };
    let singleton_wrapper_path = EdgePath::Through(Wrapper {
        kind: KindBits(3),
        field: FieldCode(8),
    });
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                multi_wrapper_caps,
                &[make_wrapper_plan(singleton_wrapper_path)],
            )
            .is_ok(),
        "singleton named wrapper must remain accepted"
    );

    let multi_through = EdgePath::Through(Wrapper {
        kind: KindBits(3),
        field: FieldCode(9),
    });
    assert_eq!(
        compiler
            .compile_with_capabilities(&[], multi_wrapper_caps, &[make_wrapper_plan(multi_through)])
            .err(),
        Some(DirectCompileError::CartesianDescendantScan),
        "EdgePath::Through over multi-valued wrapper field must be rejected"
    );

    let multi_through_any = EdgePath::ThroughAny(vec![
        WrapperBranch {
            kind: KindBits(3),
            field: WrapperField::Field(FieldCode(8)),
            tests: Vec::new(),
        },
        WrapperBranch {
            kind: KindBits(5),
            field: WrapperField::Field(FieldCode(9)),
            tests: Vec::new(),
        },
    ]);
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                multi_wrapper_caps,
                &[make_wrapper_plan(multi_through_any)],
            )
            .err(),
        Some(DirectCompileError::CartesianDescendantScan),
        "EdgePath::ThroughAny containing a multi-valued wrapper field must be rejected"
    );
}

fn single_element_plan(
    element: MatchElement,
    tests: Vec<StructuralTest>,
    conditions: Vec<MatchCondition>,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds: vec![KindBits(2)],
                tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions,
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn compile_enforces_element_specific_token_properties_vs_node_properties() {
    // R4-P0-07: `QualifiedName` supported on AST nodes (`supported_properties`) but NOT on lexical
    // tokens (`token_properties`) must compile on `MatchElement::Node` and fail with
    // `UnsupportedProperty(QualifiedName)` on `MatchElement::Token` (both StructuralTest & Condition).
    let compiler = compiler::factory::new(QuietKit);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY
            .with(SyntaxProperty::QualifiedName)
            .with(SyntaxProperty::StaticName),
        token_properties: SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName),
        ..super::harness::test_caps()
    };
    let make_fact_plan = |element: MatchElement, property: SyntaxProperty| {
        single_element_plan(
            element,
            vec![StructuralTest::Fact {
                property,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("tbl.col")),
            }],
            Vec::new(),
        )
    };
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_fact_plan(
                    MatchElement::Node,
                    SyntaxProperty::QualifiedName
                )],
            )
            .is_ok(),
        "QualifiedName on AST node must compile when in supported_properties"
    );
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_fact_plan(
                    MatchElement::Token,
                    SyntaxProperty::StaticName
                )],
            )
            .is_ok(),
        "StaticName on token must compile when in token_properties"
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_fact_plan(
                    MatchElement::Token,
                    SyntaxProperty::QualifiedName
                )],
            )
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "QualifiedName on token must fail compile-time check when absent from token_properties"
    );

    let token_cond_plan = single_element_plan(
        MatchElement::Token,
        Vec::new(),
        vec![MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::QualifiedName)),
            comparison: Comparison::Equal,
            right: MatchValue::Bytes(WordText::from("tbl.col")),
        }],
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(&[], caps, &[token_cond_plan])
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "QualifiedName condition on token slot must fail compile-time check when absent from token_properties"
    );
}

#[test]
fn compile_enforces_token_properties_on_inline_join_other_operand() {
    // R6-04: An inline `StructuralTest::Join` whose `other_slot` is a bound `MatchElement::Token`
    // MUST validate `other_prop` against `capabilities.token_properties` (not `supported_properties`),
    // regardless of edge order in the input `StructuralMatch`.
    let compiler = compiler::factory::new(QuietKit);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY
            .with(SyntaxProperty::QualifiedName)
            .with(SyntaxProperty::StaticName),
        token_properties: SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName),
        ..super::harness::test_caps()
    };

    let make_inline_join_plan = |other_prop: SyntaxProperty, token_first: bool| {
        let token_edge = StructuralEdge {
            navigation: Navigation::Child,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(10)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Operand(Count(1)),
            },
        };
        let join_edge = StructuralEdge {
            navigation: Navigation::Child,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: vec![StructuralTest::Join {
                    other_slot: Count(1),
                    other_prop: MatchProperty::Fact(other_prop),
                    self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                    comparison: Comparison::Equal,
                }],
                edges: Vec::new(),
                capture: CaptureMode::Local,
            },
        };
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(2)],
                    tests: Vec::new(),
                    edges: if token_first {
                        vec![token_edge, join_edge]
                    } else {
                        vec![join_edge, token_edge]
                    },
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        }
    };

    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_inline_join_plan(SyntaxProperty::QualifiedName, true)],
            )
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "node-only property on bound token `other_slot` must fail with UnsupportedProperty"
    );
    assert_eq!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_inline_join_plan(SyntaxProperty::QualifiedName, false)],
            )
            .err(),
        Some(DirectCompileError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "forward-referenced token `other_slot` must also fail with UnsupportedProperty"
    );
    assert!(
        compiler
            .compile_with_capabilities(
                &[],
                caps,
                &[make_inline_join_plan(SyntaxProperty::StaticName, true)],
            )
            .is_ok(),
        "token-supported property on bound token `other_slot` must compile cleanly"
    );
}
