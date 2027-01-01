//! Contract and unit tests for `PatternLowererServicePort`.

use super::factory;
use super::interface::PatternLowererServicePort;
use crate::compare_plan::concepts::compare_lowerer;
use crate::pattern_lower;
use crate::pattern_plan::types::{
    BoundWrapperBranch, BoundWrapperField, CaptureMode, Comparison, EdgeKey, EdgePath,
    EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition, MatchElement, MatchExtent,
    MatchProperty, MatchValue, Navigation, PatternFault, Seal, SlotNames, StructuralEdge,
    StructuralFactValue, StructuralMatch, StructuralTest, Wrapper,
};
use crate::query_builder::concepts::builder as builder_core;
use crate::query_builder::factory as qb_factory;
use crate::query_builder::interface::QueryBuilderServicePort as _;
use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use crate::query_builder::types::FactDisjunction;
use crate::query_builder::types::{
    BranchCount, ContextAxis, FactCondition, FactExpr, FactProperty, NodeTest,
};
use crate::query_builder::types::{OrderComparison, SuppressionPolicy};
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
            SlotNames(vec![WordText::from("x")]),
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

    let mut target_node = AutoAnchor::kind("name");
    target_node.auto_bind = CaptureBinding::Named("t".into());

    let mut r_node = AutoAnchor::kind("name");
    r_node.auto_bind = CaptureBinding::Named("r".into());
    r_node.auto_tests = vec![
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
    let mut value_node = AutoAnchor::any();
    value_node.auto_edges = vec![ContextEdge::direct(ContextAxis::Contains, r_node)];

    let mut absent_value = ContextEdge::direct(ContextAxis::Field("value".into()), value_node);
    absent_value.seal = BranchCount::Absent;

    let mut root = AutoAnchor::kind("assign");
    root.auto_bind = CaptureBinding::Named("a".into());
    root.auto_edges = vec![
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
        SlotNames(vec![
            WordText::from("r"),
            WordText::from("l"),
            WordText::from("rg"),
        ])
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
            BoundWrapperBranch {
                kind: KindBits::from(3_u16),
                field: BoundWrapperField::Field(FieldCode::from(6_u16)),
                tests: Vec::new(),
            },
            BoundWrapperBranch {
                kind: KindBits::from(2_u16),
                field: BoundWrapperField::Field(FieldCode::from(5_u16)),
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
    let build_chain = |navigation: Navigation| {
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
                    navigation,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: current,
                }],
                capture,
            };
        }
        MatchClause {
            root: current,
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        }
    };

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
    let finalized = lowerer
        .finalize_clause(
            build_chain(Navigation::Child),
            SlotNames(vec![WordText::from("r")]),
            &vocab,
            Count(8),
            MultiValuedFields::EMPTY,
        )
        .expect("depth-3000 nested child chain finalizes iteratively");
    let mut depth = 0_usize;
    let mut cursor = &finalized.root;
    while let Some(edge) = cursor.edges.first() {
        depth += 1;
        cursor = &edge.target;
    }
    assert_eq!(depth, DEPTH);
    assert_eq!(finalized.root.edges[0].key, EdgeKey::Unkeyed);
    assert_eq!(
        lowerer.finalize_clause(
            build_chain(Navigation::Descendant),
            SlotNames(vec![WordText::from("r")]),
            &vocab,
            Count(8),
            MultiValuedFields::EMPTY,
        ),
        Err(PatternFault::NestedDescendantScanForbidden),
        "depth-3000 nested unkeyed descendant chain must reject iteratively without stack overflow"
    );
}

#[test]
fn infers_edge_key_from_inline_join_on_exists_absent_first_and_last_siblings() {
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("program".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("program".to_owned()),
            KindWord::from("decl".to_owned()),
            KindWord::from("ident".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),
            FieldWord::from("name".to_owned()),
        ],
        fixed: Vec::new(),
    };
    let lowerer = factory::new(Off);

    // 1. Direct root inline StructuralTest::Join on After with Exists, Absent, First, Last.
    for seal in [Seal::Exists, Seal::Absent, Seal::First, Seal::Last] {
        let clause = MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(1_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(1_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: vec![StructuralTest::Join {
                            other_slot: Count(0),
                            other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                            comparison: Comparison::Equal,
                        }],
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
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
                SlotNames(vec![WordText::from("a")]),
                &vocab,
                Count(3),
                MultiValuedFields::EMPTY,
            )
            .expect("inline join sibling clause finalizes");
        assert!(
            matches!(
                finalized.root.edges[0].key,
                EdgeKey::Equal {
                    sibling: Count(1),
                    owner: Count(0),
                    property: MatchProperty::Fact(SyntaxProperty::StaticName),
                }
            ),
            "seal {seal:?} with inline Join must infer EdgeKey::Equal, got {:?}",
            finalized.root.edges[0].key
        );
        assert_eq!(
            finalized.root.edges[0].target.capture,
            CaptureMode::KeyOnly(Count(1))
        );
    }

    // 2. Nested inline Join under Seal::Absent on After infers KeyedNested and drops redundant test.
    let nested_absent = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::After,
                through: EdgePath::Direct,
                seal: Seal::Absent,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits::from(1_u16)],
                    line_spatial: LineSpatialFilter::Any,
                    tests: Vec::new(),
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Field(FieldCode::from(1_u16)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            element: MatchElement::Node,
                            kinds: vec![KindBits::from(2_u16)],
                            line_spatial: LineSpatialFilter::Any,
                            tests: vec![StructuralTest::Join {
                                other_slot: Count(0),
                                other_prop: MatchProperty::Text,
                                self_prop: MatchProperty::Text,
                                comparison: Comparison::Equal,
                            }],
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
                        },
                    }],
                    capture: CaptureMode::Local,
                },
            }],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized_nested = lowerer
        .finalize_clause(
            nested_absent,
            SlotNames(vec![WordText::from("a")]),
            &vocab,
            Count(3),
            MultiValuedFields::EMPTY,
        )
        .expect("nested inline join under Absent finalizes");
    assert_eq!(
        finalized_nested.root.edges[0].key,
        EdgeKey::Equal {
            sibling: Count(1),
            owner: Count(0),
            property: MatchProperty::Text,
        }
    );
    assert!(
        finalized_nested.root.edges[0].target.edges[0]
            .target
            .tests
            .is_empty(),
        "promoted nested inline Join must be removed so the sibling key index stays cacheable"
    );

    // 3. Outer clause.conditions on Seal::First/Seal::Last MUST NOT infer EdgeKey::Equal.
    for seal in [Seal::First, Seal::Last] {
        let clause = MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(1_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(1_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::StaticName)),
            }],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        };
        let finalized = lowerer
            .finalize_clause(
                clause,
                SlotNames(vec![WordText::from("a"), WordText::from("b")]),
                &vocab,
                Count(3),
                MultiValuedFields::EMPTY,
            )
            .expect("outer condition on First/Last finalizes");
        assert_eq!(
            finalized.root.edges[0].key,
            EdgeKey::Unkeyed,
            "outer condition on {seal:?} must NOT alter positional First/Last selection"
        );
    }
}

#[test]
fn promotes_exists_only_fact_predicates_and_demotes_dead_operands_without_touching_first_or_last() {
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("program".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("program".to_owned()),
            KindWord::from("call".to_owned()),
            KindWord::from("arg".to_owned()),
        ],
        fields: vec![
            FieldWord::from(String::new()),
            FieldWord::from("callee".to_owned()),
            FieldWord::from("args".to_owned()),
        ],
        fixed: Vec::new(),
    };
    let lowerer = factory::new(Off);

    // 1. Exists-only child Operand with single-slot Fact + Text predicates promotes and demotes to Local.
    let exists_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Field(FieldCode::from(1_u16)),
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits::from(2_u16)],
                    line_spatial: LineSpatialFilter::Any,
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Operand(Count(1)),
                },
            }],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: vec![
            MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("dataclass")),
            },
            MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Text),
                comparison: Comparison::EndsWith,
                right: MatchValue::Bytes(WordText::from("dataclass")),
            },
        ],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized_exists = lowerer
        .finalize_clause(
            exists_clause.clone(),
            SlotNames(vec![WordText::from("c"), WordText::from("f")]),
            &vocab,
            Count(3),
            MultiValuedFields::EMPTY,
        )
        .expect("exists clause finalizes");
    assert!(finalized_exists.conditions.is_empty());
    let callee = &finalized_exists.root.edges[0].target;
    assert_eq!(callee.capture, CaptureMode::Local);
    assert_eq!(
        callee.tests,
        vec![
            StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Bytes(WordText::from("dataclass")),
            },
            StructuralTest::EndsWith(WordText::from("dataclass")),
        ]
    );

    // 2. Pinned slot (e.g. Stage-1 extract column) promotes tests but stays CaptureMode::Operand.
    let finalized_pinned = lowerer
        .finalize_clause_with_pinned(
            exists_clause,
            SlotNames(vec![WordText::from("c"), WordText::from("f")]),
            &vocab,
            Count(3),
            MultiValuedFields::EMPTY,
            &[Count(1)],
        )
        .expect("pinned clause finalizes");
    assert!(finalized_pinned.conditions.is_empty());
    assert_eq!(
        finalized_pinned.root.edges[0].target.capture,
        CaptureMode::Operand(Count(1))
    );

    // 3. Slots under Seal::First and Seal::Last MUST NOT have conditions promoted or Operand demoted.
    for seal in [Seal::First, Seal::Last] {
        let bounded_clause = MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(1_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(2_u16)),
                    through: EdgePath::Direct,
                    seal,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(2_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Fact(SyntaxProperty::StaticName)),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("target")),
            }],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        };
        let finalized_bounded = lowerer
            .finalize_clause(
                bounded_clause,
                SlotNames(vec![WordText::from("c"), WordText::from("arg")]),
                &vocab,
                Count(3),
                MultiValuedFields::EMPTY,
            )
            .expect("bounded clause finalizes");
        assert_eq!(
            finalized_bounded.conditions.len(),
            1,
            "predicate under {seal:?} must NOT be pushed down into shape.tests"
        );
        assert!(finalized_bounded.root.edges[0].target.tests.is_empty());
        assert_eq!(
            finalized_bounded.root.edges[0].target.capture,
            CaptureMode::Operand(Count(1))
        );
    }
}

fn nested_descendant_join_clause(outer_nav: Navigation) -> MatchClause {
    let ref_edge = StructuralEdge {
        navigation: Navigation::Field(FieldCode::from(1_u16)),
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(3_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(1)),
        },
    };
    let desc_edge = StructuralEdge {
        navigation: Navigation::Descendant,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(2_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: vec![StructuralTest::Join {
                other_slot: Count(1),
                other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                comparison: Comparison::Equal,
            }],
            edges: Vec::new(),
            capture: CaptureMode::Local,
        },
    };
    let outer_edge = StructuralEdge {
        navigation: outer_nav,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![desc_edge],
            capture: CaptureMode::Local,
        },
    };
    MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![ref_edge, outer_edge],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    }
}

#[test]
fn outer_child_or_field_edge_never_steals_inline_join_from_nested_descendant() {
    let lowerer = factory::new(Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "section", "entry", "ref_node"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "target", "body"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };

    for outer_nav in [Navigation::Child, Navigation::Field(FieldCode::from(2_u16))] {
        let finalized = lowerer
            .finalize_clause(
                nested_descendant_join_clause(outer_nav),
                SlotNames(vec![WordText::from("d"), WordText::from("r")]),
                &vocab,
                Count(4),
                MultiValuedFields::EMPTY,
            )
            .expect("clause with nested keyed descendant finalizes");

        let outer_edge = finalized
            .root
            .edges
            .iter()
            .find(|edge| edge.navigation == outer_nav)
            .expect("outer Child/Field edge present");
        assert_eq!(
            outer_edge.key,
            EdgeKey::Unkeyed,
            "outer {outer_nav:?} edge must not steal inline Join across Navigation::Descendant"
        );
        assert_eq!(outer_edge.target.edges.len(), 1);
        let desc_edge = &outer_edge.target.edges[0];
        assert_eq!(desc_edge.navigation, Navigation::Descendant);
        assert!(
            matches!(
                desc_edge.key,
                EdgeKey::Equal {
                    owner,
                    property: MatchProperty::Fact(SyntaxProperty::StaticName),
                    ..
                } if owner == Count(1)
            ),
            "inner Navigation::Descendant must retain O(1) EdgeKey::Equal, got {:?}",
            desc_edge.key
        );
    }
}

#[test]
fn child_or_field_with_sibling_pos_filter_never_promotes_inline_join_onto_edge_key() {
    let lowerer = factory::new(Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "item", "inner", "marker"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "key_ref", "slot"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    let clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(1_u16)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(3_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(1_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: vec![
                            StructuralEdge {
                                navigation: Navigation::After,
                                through: EdgePath::Direct,
                                seal: Seal::First,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    element: MatchElement::Node,
                                    kinds: Vec::new(),
                                    line_spatial: LineSpatialFilter::Any,
                                    tests: Vec::new(),
                                    edges: Vec::new(),
                                    capture: CaptureMode::Local,
                                },
                            },
                            StructuralEdge {
                                navigation: Navigation::Field(FieldCode::from(2_u16)),
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    element: MatchElement::Node,
                                    kinds: vec![KindBits::from(2_u16)],
                                    line_spatial: LineSpatialFilter::Any,
                                    tests: vec![StructuralTest::Join {
                                        other_slot: Count(1),
                                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                        comparison: Comparison::Equal,
                                    }],
                                    edges: Vec::new(),
                                    capture: CaptureMode::Local,
                                },
                            },
                        ],
                        capture: CaptureMode::Local,
                    },
                },
            ],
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
            SlotNames(vec![WordText::from("d"), WordText::from("k")]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        )
        .expect("clause with Child pos_filter and nested inline join finalizes");

    let child_edge = finalized
        .root
        .edges
        .iter()
        .find(|edge| edge.navigation == Navigation::Child)
        .expect("Child edge present");
    assert_eq!(
        child_edge.key,
        EdgeKey::Unkeyed,
        "Child edge with sibling pos_filter must stay Unkeyed so inline Join is never erased"
    );
    let slot_edge = child_edge
        .target
        .edges
        .iter()
        .find(|edge| edge.navigation == Navigation::Field(FieldCode::from(2_u16)))
        .expect("nested Field edge present");
    assert!(
        slot_edge.target.tests.iter().any(|test| matches!(
            test,
            StructuralTest::Join {
                other_slot,
                comparison: Comparison::Equal,
                ..
            } if *other_slot == Count(1)
        )),
        "nested inline StructuralTest::Join must remain intact when Child stays Unkeyed"
    );
}

#[test]
fn file_root_allows_one_emitting_plus_one_absent_descendant_but_rejects_two_emitting_and_node_absent()
 {
    let lowerer = factory::new(Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "comment"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let make_desc = |seal: Seal, cap: CaptureMode| StructuralEdge {
        navigation: Navigation::Descendant,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: cap,
        },
    };

    // 1. File root with 1 emitting Descendant + 1 Seal::Absent Descendant PASSES (O(N) + O(N)).
    let file_ok = MatchClause {
        root: StructuralMatch {
            element: MatchElement::File,
            kinds: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                make_desc(Seal::Exists, CaptureMode::Operand(Count(1))),
                make_desc(Seal::Absent, CaptureMode::Local),
            ],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Span(Count(1)),
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized_file = lowerer
        .finalize_clause(
            file_ok,
            SlotNames(vec![WordText::from("f"), WordText::from("c")]),
            &vocab,
            Count(2),
            MultiValuedFields::EMPTY,
        )
        .expect("File root must allow 1 emitting Descendant + 1 Seal::Absent Descendant");
    assert_eq!(finalized_file.root.edges.len(), 2);

    // 2. File root with 2 emitting unkeyed Descendants MUST fail.
    let file_two_emit = MatchClause {
        root: StructuralMatch {
            element: MatchElement::File,
            kinds: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                make_desc(Seal::Exists, CaptureMode::Operand(Count(1))),
                make_desc(Seal::Exists, CaptureMode::Local),
            ],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Span(Count(1)),
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    assert_eq!(
        lowerer.finalize_clause(
            file_two_emit,
            SlotNames(vec![WordText::from("f"), WordText::from("c")]),
            &vocab,
            Count(2),
            MultiValuedFields::EMPTY,
        ),
        Err(PatternFault::UnboundedMultiDescendantForbidden)
    );

    // 3. Non-File Node root with 1 emitting + 1 Seal::Absent Descendant MUST fail.
    let node_two = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                make_desc(Seal::Exists, CaptureMode::Operand(Count(1))),
                make_desc(Seal::Absent, CaptureMode::Local),
            ],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Span(Count(1)),
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    assert_eq!(
        lowerer.finalize_clause(
            node_two,
            SlotNames(vec![WordText::from("d"), WordText::from("c")]),
            &vocab,
            Count(2),
            MultiValuedFields::EMPTY,
        ),
        Err(PatternFault::UnboundedMultiDescendantForbidden)
    );
}

#[test]
fn up_then_fan_out_rejects_unselective_single_field_then_parent_then_descendant() {
    let lowerer = factory::new(Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "stmt", "slot", "leaf"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "inner"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    let make_clause = |field_tests: Vec<StructuralTest>| MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Field(FieldCode::from(1_u16)),
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    element: MatchElement::Node,
                    kinds: vec![KindBits::from(2_u16)],
                    line_spatial: LineSpatialFilter::Any,
                    tests: field_tests,
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            element: MatchElement::Node,
                            kinds: vec![KindBits::from(1_u16)],
                            line_spatial: LineSpatialFilter::Any,
                            tests: Vec::new(),
                            edges: vec![StructuralEdge {
                                navigation: Navigation::Descendant,
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    element: MatchElement::Node,
                                    kinds: vec![KindBits::from(3_u16)],
                                    line_spatial: LineSpatialFilter::Any,
                                    tests: Vec::new(),
                                    edges: Vec::new(),
                                    capture: CaptureMode::Local,
                                },
                            }],
                            capture: CaptureMode::Local,
                        },
                    }],
                    capture: CaptureMode::Local,
                },
            }],
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };

    // Unselective root -> single-valued Field -> Parent -> Descendant MUST be rejected.
    assert_eq!(
        lowerer.finalize_clause(
            make_clause(Vec::new()),
            SlotNames(vec![WordText::from("s")]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        ),
        Err(PatternFault::UpThenFanOutForbidden)
    );

    // Selective single-valued Field target makes the root selective -> PASSES.
    let finalized_sel = lowerer
        .finalize_clause(
            make_clause(vec![StructuralTest::EndsWith(WordText::from("needle"))]),
            SlotNames(vec![WordText::from("s")]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        )
        .expect("selective single-valued Field target must pass");
    assert_eq!(finalized_sel.root.edges.len(), 1);
}

#[test]
fn promote_preserves_capture_referenced_only_by_through_any_wrapper_tests() {
    let lowerer = factory::new(Off);
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "wrap", "leaf", "ref_node"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "lhs", "rhs", "inner"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    let clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(1_u16)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(3_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode::from(2_u16)),
                    through: EdgePath::ThroughAny(vec![BoundWrapperBranch {
                        kind: KindBits::from(1_u16),
                        field: BoundWrapperField::Field(FieldCode::from(3_u16)),
                        tests: vec![StructuralTest::Join {
                            other_slot: Count(1),
                            other_prop: MatchProperty::Text,
                            self_prop: MatchProperty::Text,
                            comparison: Comparison::Equal,
                        }],
                    }]),
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(2_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                },
            ],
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
            SlotNames(vec![WordText::from("d"), WordText::from("lhs")]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        )
        .expect("ThroughAny wrapper-referenced capture clause finalizes");
    assert_eq!(
        finalized.root.edges[0].target.capture,
        CaptureMode::Operand(Count(1)),
        "capture slot referenced by EdgePath::ThroughAny wrapper tests must NOT be demoted to Local"
    );
}

#[test]
fn scalar_text_unequal_and_op_eq_unequal_promote_zero_alloc_and_demote_two_unkeyed_exists() {
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("root"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["root", "bin_expr", "lhs", "rhs"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["".to_owned()].into_iter().map(FieldWord::from).collect(),
        fixed: Vec::new(),
    };
    let lowerer = factory::new(Off);

    // Two independent unkeyed Exists child edges filtered by `a.text != "x"` and `"y" != b.text`
    // must promote to StructuralTest::ExcludeSource and demote both captures to Local (no PatternFault::Element).
    let text_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(2_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(3_u16)],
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
        conditions: vec![
            MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Text),
                comparison: Comparison::Unequal,
                right: MatchValue::Bytes(WordText::from("x")),
            },
            MatchCondition {
                left: MatchValue::Bytes(WordText::from("y")),
                comparison: Comparison::Unequal,
                right: MatchValue::Read(Count(2), MatchProperty::Text),
            },
        ],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized_text = lowerer
        .finalize_clause(
            text_clause,
            SlotNames(vec![
                WordText::from("r"),
                WordText::from("a"),
                WordText::from("b"),
            ]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        )
        .expect("two unkeyed Exists child edges with scalar Text != finalize cleanly");
    assert!(finalized_text.conditions.is_empty());
    assert_eq!(
        finalized_text.root.edges[0].target.capture,
        CaptureMode::Local
    );
    assert_eq!(
        finalized_text.root.edges[1].target.capture,
        CaptureMode::Local
    );
    assert_eq!(
        finalized_text.root.edges[0].target.tests,
        vec![StructuralTest::ExcludeSource(WordText::from("x"))]
    );
    assert_eq!(
        finalized_text.root.edges[1].target.tests,
        vec![StructuralTest::ExcludeSource(WordText::from("y"))]
    );

    // Two independent unkeyed Exists child edges filtered by `a.op == "+"` and `"-" != b.op`
    // must promote to StructuralTest::{Op, ExcludeOp} and demote both captures to Local.
    let op_clause = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(1_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: vec![
                StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(2_u16)],
                        line_spatial: LineSpatialFilter::Any,
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Child,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits::from(3_u16)],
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
        conditions: vec![
            MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::Op),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("+")),
            },
            MatchCondition {
                left: MatchValue::Bytes(WordText::from("-")),
                comparison: Comparison::Unequal,
                right: MatchValue::Read(Count(2), MatchProperty::Op),
            },
        ],
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let finalized_op = lowerer
        .finalize_clause(
            op_clause,
            SlotNames(vec![
                WordText::from("r"),
                WordText::from("a"),
                WordText::from("b"),
            ]),
            &vocab,
            Count(4),
            MultiValuedFields::EMPTY,
        )
        .expect("two unkeyed Exists child edges with scalar Op ==/!= finalize cleanly");
    assert!(finalized_op.conditions.is_empty());
    assert_eq!(
        finalized_op.root.edges[0].target.capture,
        CaptureMode::Local
    );
    assert_eq!(
        finalized_op.root.edges[1].target.capture,
        CaptureMode::Local
    );
    assert_eq!(
        finalized_op.root.edges[0].target.tests,
        vec![StructuralTest::Op(WordText::from("+"))]
    );
    assert_eq!(
        finalized_op.root.edges[1].target.tests,
        vec![StructuralTest::ExcludeOp(WordText::from("-"))]
    );
}
