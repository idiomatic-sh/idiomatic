//! Contract and unit tests for `PatternLowererServicePort`.

use super::factory;
use super::interface::PatternLowererServicePort;
use crate::compare_plan::concepts::compare_lowerer;
use crate::pattern_lower;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchProperty, MatchValue, Navigation, PatternFault,
    Seal, StructuralEdge, StructuralMatch, StructuralTest, Wrapper, WrapperBranch, WrapperField,
};
use crate::query_builder::concepts::builder as builder_core;
use crate::query_builder::factory as qb_factory;
use crate::query_builder::interface::QueryBuilderServicePort as _;
use crate::query_builder::types::{
    CaptureBinding, ContextAxis, ContextEdge, EdgeSeal, EmitExtent, FactCondition, FactDisjunction,
    FactExpr, FactProperty, NodeAnchor, NodeTest, OrderComparison, QueryClause, QuerySpec, RuleArm,
    SuppressionPolicy,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldCode,
    FieldWord, FixedName, KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxProperty,
    SyntaxPropertyMask, WordText,
};
use ryo_relations::table::types::Count;

mod inversion;

pub(super) fn default_caps(multi_valued_fields: MultiValuedFields) -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

fn check(lowerer: &impl PatternLowererServicePort) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from("root".to_owned())],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: vec![StructuralTest::Source(WordText::from("abc"))],
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized = lowerer
        .finalize_clause(
            clause,
            vec![WordText::from("x")],
            &vocabulary,
            1_usize.into(),
            MultiValuedFields::EMPTY,
        )
        .expect("finalize clause");
    assert_eq!(finalized.root.capture, CaptureMode::Project);
    lowerer
        .check_descendant_scans(&finalized.root, &vocabulary, MultiValuedFields::EMPTY)
        .expect("check descendant scans");
}

#[test]
fn pattern_lowerer_contract_covers_all_methods() {
    check(&factory::new(Off));
}

#[test]
fn finalizes_correlated_not_exists_joins_and_file_stream_or_groups() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("assign".to_owned()),
            KindWord::from("name".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![
            FieldWord::from("target".to_owned()),
            FieldWord::from("value".to_owned()),
            FieldWord::from("body".to_owned()),
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let caps = default_caps(MultiValuedFields::EMPTY);
    let pat = pattern_lower::factory::new(factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let builder = qb_factory::new(builder_core::factory::new(pat, cmp, Off), Off);

    let mut target_node = NodeAnchor::kind("name");
    target_node.node_bind = CaptureBinding::Named("t".into());

    let mut r_node = NodeAnchor::kind("name");
    r_node.node_bind = CaptureBinding::Named("r".into());
    r_node.node_tests = vec![
        NodeTest::Join {
            other: "t".into(),
            other_prop: FactProperty::Fact(SyntaxProperty::StaticName),
            self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
            comparison: OrderComparison::Equal,
        },
        NodeTest::Join {
            other: "a".into(),
            other_prop: FactProperty::Start,
            self_prop: FactProperty::Start,
            comparison: OrderComparison::Greater,
        },
    ];
    let mut value_node = NodeAnchor::any();
    value_node.node_edges = vec![ContextEdge::direct(ContextAxis::Contains, r_node)];

    let mut absent_value = ContextEdge::direct(ContextAxis::Field("value".into()), value_node);
    absent_value.seal = EdgeSeal::Absent;

    let mut root = NodeAnchor::kind("assign");
    root.node_bind = CaptureBinding::Named("a".into());
    root.node_edges = vec![
        ContextEdge::direct(ContextAxis::Field("target".into()), target_node),
        absent_value,
    ];

    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            or_groups: vec![FactDisjunction {
                branches: vec![
                    vec![FactCondition::eq(
                        FactExpr::FirstInFile(Box::new(FactExpr::fact(
                            "t",
                            SyntaxProperty::StaticName,
                        ))),
                        FactExpr::fact("t", SyntaxProperty::StaticName),
                    )],
                    vec![FactCondition::eq(
                        FactExpr::PrevInFile(Box::new(FactExpr::Lower(Box::new(FactExpr::fact(
                            "t",
                            SyntaxProperty::StaticName,
                        ))))),
                        FactExpr::Lower(Box::new(FactExpr::fact("t", SyntaxProperty::StaticName))),
                    )],
                ],
            }],
            ..QueryClause::matching(root)
        },
        primary: "a".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = builder
        .build_match(&spec, &vocabulary, 3_usize.into(), caps)
        .expect("correlated not exists + file stream or group");
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(
        plan.first.root.edges[0].target.capture,
        CaptureMode::Operand(1_usize.into())
    );
    let join_tests = &plan.first.root.edges[1].target.edges[0].target.tests;
    assert_eq!(join_tests.len(), 2);
    assert!(matches!(
        &join_tests[0],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
            comparison: Comparison::Equal,
        } if other_slot.0 == 1
    ));
    assert!(matches!(
        &join_tests[1],
        StructuralTest::Join {
            other_slot,
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Greater,
        } if other_slot.0 == 0
    ));
    assert_eq!(plan.first.or_groups.len(), 1);
}

#[test]
fn stage1_cartesian_guard_rejects_unkeyed_multi_valued_fields_and_wrappers() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("test")),
        kinds: vec![
            KindWord::from("dict".to_owned()),
            KindWord::from("binary".to_owned()),
            KindWord::from("list".to_owned()),
            KindWord::from("group".to_owned()),
            KindWord::from("name".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),
            FieldWord::from("lhs".to_owned()),
            FieldWord::from("rhs".to_owned()),
            FieldWord::from("keys".to_owned()),
            FieldWord::from("values".to_owned()),
            FieldWord::from("elts".to_owned()),
            FieldWord::from("inner".to_owned()),
        ],
        fixed: vec![FixedName::from("=".to_owned())],
    };
    let multi = MultiValuedFields::EMPTY
        | FieldCode::from(3_u16)
        | FieldCode::from(4_u16)
        | FieldCode::from(5_u16);
    let lowerer = factory::new(Off);

    let two_field_clause = |root_kind: u16,
                            left_field: u16,
                            right_field: u16,
                            through: EdgePath,
                            cond: MatchCondition| MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(root_kind)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(left_field)),
                    through: through.clone(),
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(4_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(right_field)),
                    through,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(4_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(2)),
                    },
                },
            ],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: vec![cond],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let names = || {
        vec![
            WordText::from("r"),
            WordText::from("l"),
            WordText::from("rg"),
        ]
    };
    let lt_start = MatchCondition {
        left: MatchValue::Read(Count(1), MatchProperty::Start),
        comparison: Comparison::Less,
        right: MatchValue::Read(Count(2), MatchProperty::Start),
    };
    let eq_text = MatchCondition {
        left: MatchValue::Read(Count(1), MatchProperty::Text),
        comparison: Comparison::Equal,
        right: MatchValue::Read(Count(2), MatchProperty::Text),
    };
    let eq_static = MatchCondition {
        left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
        comparison: Comparison::Equal,
        right: MatchValue::Read(Count(2), MatchProperty::Fact(SyntaxProperty::StaticName)),
    };

    let singleton_ok = lowerer
        .finalize_clause(
            two_field_clause(1, 1, 2, EdgePath::Direct, eq_text),
            names(),
            &vocabulary,
            5_usize.into(),
            multi,
        )
        .expect("singleton lhs + rhs must be accepted");
    assert_eq!(singleton_ok.root.edges.len(), 2);

    assert_eq!(
        lowerer.finalize_clause(
            two_field_clause(0, 3, 4, EdgePath::Direct, lt_start.clone()),
            names(),
            &vocabulary,
            5_usize.into(),
            multi,
        ),
        Err(PatternFault::Element)
    );

    let keyed_multi = lowerer
        .finalize_clause(
            two_field_clause(0, 3, 4, EdgePath::Direct, eq_static),
            names(),
            &vocabulary,
            5_usize.into(),
            multi,
        )
        .expect("keyed multi-valued fields accepted");
    assert_eq!(keyed_multi.root.edges.len(), 2);

    let singleton_wrapper = lowerer
        .finalize_clause(
            two_field_clause(
                1,
                1,
                2,
                EdgePath::Through(Wrapper {
                    kind: KindBits::from(3_u16),
                    field: FieldCode::from(6_u16),
                }),
                lt_start.clone(),
            ),
            names(),
            &vocabulary,
            5_usize.into(),
            multi,
        )
        .expect("singleton wrapper through(w)* must be accepted");
    assert_eq!(singleton_wrapper.root.edges.len(), 2);

    for bad_path in [
        EdgePath::Through(Wrapper {
            kind: KindBits::from(2_u16),
            field: FieldCode::from(5_u16),
        }),
        EdgePath::ThroughAny(vec![
            WrapperBranch {
                kind: KindBits::from(3_u16),
                field: WrapperField::Field(FieldCode::from(6_u16)),
                tests: Vec::new(),
            },
            WrapperBranch {
                kind: KindBits::from(2_u16),
                field: WrapperField::Field(FieldCode::from(5_u16)),
                tests: Vec::new(),
            },
        ]),
    ] {
        assert_eq!(
            lowerer.finalize_clause(
                two_field_clause(1, 1, 2, bad_path, lt_start.clone()),
                names(),
                &vocabulary,
                5_usize.into(),
                multi,
            ),
            Err(PatternFault::Element)
        );
    }
}

#[test]
fn depth_3000_nested_descendant_chains_finalize_linearly() {
    const DEPTH: usize = 3_000;
    let mut current = StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![KindBits::from(1_u16)],
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Local,
    };
    for step in 0..DEPTH {
        let capture = if step + 1 == DEPTH {
            CaptureMode::Project
        } else {
            CaptureMode::Local
        };
        current = StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Descendant,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: current,
            }],
            capture,
        };
    }

    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("block".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("unused".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let lowerer = factory::new(Off);
    let clause = MatchClause {
        root: current,
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized = lowerer
        .finalize_clause(
            clause,
            vec![WordText::from("r")],
            &vocab,
            Count(8),
            MultiValuedFields::EMPTY,
        )
        .expect("depth-3000 nested contains finalizes iteratively");
    let mut depth = 0_usize;
    let mut cursor = &finalized.root;
    while let Some(edge) = cursor.edges.first() {
        depth += 1;
        cursor = &edge.target;
    }
    assert_eq!(depth, DEPTH);
    assert_eq!(finalized.root.edges[0].key, EdgeKey::Unkeyed);
}
