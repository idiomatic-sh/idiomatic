//! Plan families for differential oracle verification across axes, seals, joins, screening, and root inversion.

#![cfg(test)]

use super::super::corpus::fixtures::{
    K_BIN, K_BLOCK, K_CALL, K_IDENT, K_LIT, K_OP_TAG_A, K_TOK_OP, K_TOK_PUNCT, K_WRAP,
};
use ryo_language::{FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

pub(in super::super) fn node(
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds,
        tests,
        edges,
        capture,
    }
}

pub(in super::super) fn elem(
    element: MatchElement,
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
    edges: Vec<StructuralEdge>,
    capture: CaptureMode,
) -> StructuralMatch {
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element,
        kinds,
        tests,
        edges,
        capture,
    }
}

pub(in super::super) fn edge(
    navigation: Navigation,
    seal: Seal,
    target: StructuralMatch,
) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key: EdgeKey::Unkeyed,
        target,
    }
}

pub(in super::super) fn keyed_edge(
    navigation: Navigation,
    seal: Seal,
    key: EdgeKey,
    target: StructuralMatch,
) -> StructuralEdge {
    StructuralEdge {
        navigation,
        through: EdgePath::Direct,
        seal,
        key,
        target,
    }
}

pub(in super::super) fn plan(
    root: StructuralMatch,
    conditions: Vec<MatchCondition>,
    extent: MatchExtent,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root,
            conditions,
            or_groups: Vec::new(),
            extent,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

fn comprehensive_anchor_and_descendant_plans() -> Vec<MatchPlan> {
    vec![
        // 0: Field(1) Exists + Source literal + Ancestor + AncestorCount >= 1.
        plan(
            node(
                vec![KindBits(K_CALL)],
                Vec::new(),
                vec![
                    edge(
                        Navigation::Field(FieldCode(1)),
                        Seal::Exists,
                        node(
                            vec![KindBits(K_IDENT)],
                            vec![StructuralTest::Source(WordText::from("alpha_fn"))],
                            Vec::new(),
                            CaptureMode::Operand(Count(1)),
                        ),
                    ),
                    edge(
                        Navigation::Ancestor,
                        Seal::Exists,
                        node(
                            vec![KindBits(K_BLOCK)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                ],
                CaptureMode::Project,
            ),
            vec![MatchCondition {
                left: MatchValue::AncestorCount(
                    Count(0),
                    vec![KindBits(K_BLOCK), KindBits(K_WRAP)],
                ),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(1_i64.into()),
            }],
            MatchExtent::Single,
        ),
        // 1: Capturing Descendant Exists (all witnesses) with Span extent.
        plan(
            node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                vec![edge(
                    Navigation::Descendant,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_IDENT)],
                        vec![StructuralTest::Fact {
                            property: SyntaxProperty::StaticName,
                            comparison: Comparison::Equal,
                            value: StructuralFactValue::Bytes(WordText::from("beta_fn")),
                        }],
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
    ]
}

fn comprehensive_seal_plans() -> Vec<MatchPlan> {
    vec![
        // 2: Seal::First child capture + Span extent.
        plan(
            node(
                vec![KindBits(K_BLOCK), KindBits(K_WRAP)],
                Vec::new(),
                vec![edge(
                    Navigation::Child,
                    Seal::First,
                    node(
                        vec![KindBits(K_IDENT), KindBits(K_CALL)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
        // 3: Seal::Last child capture + Span extent.
        plan(
            node(
                vec![KindBits(K_BLOCK), KindBits(K_WRAP)],
                Vec::new(),
                vec![edge(
                    Navigation::Child,
                    Seal::Last,
                    node(
                        vec![KindBits(K_IDENT), KindBits(K_LIT)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
        // 4: Negation (Seal::Absent on Descendant + Ancestor).
        plan(
            node(
                vec![KindBits(K_CALL), KindBits(K_BIN)],
                vec![StructuralTest::Tag(vec![KindBits(K_OP_TAG_A)])],
                vec![
                    edge(
                        Navigation::Descendant,
                        Seal::Absent,
                        node(
                            vec![KindBits(K_LIT)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                    edge(
                        Navigation::Ancestor,
                        Seal::Absent,
                        node(
                            vec![KindBits(K_WRAP)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                ],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
    ]
}

fn comprehensive_sibling_plans() -> Vec<MatchPlan> {
    vec![
        // 5: Mixed token & node children (`Element` union + direct `Token` child).
        plan(
            node(
                vec![KindBits(K_BLOCK), KindBits(K_WRAP)],
                Vec::new(),
                vec![
                    edge(
                        Navigation::Field(FieldCode(1)),
                        Seal::Exists,
                        elem(
                            MatchElement::Token,
                            vec![KindBits(K_TOK_OP)],
                            vec![StructuralTest::Source(WordText::from("+"))],
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                    edge(
                        Navigation::Child,
                        Seal::MoreThan(Count(1)),
                        elem(
                            MatchElement::Element,
                            vec![KindBits(K_IDENT), KindBits(K_TOK_OP), KindBits(K_TOK_PUNCT)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                ],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        // 6: Sibling `After` + `Before` with `NumericValue` comparison.
        plan(
            node(
                vec![KindBits(K_IDENT)],
                Vec::new(),
                vec![
                    edge(
                        Navigation::After,
                        Seal::Exists,
                        node(
                            vec![KindBits(K_IDENT)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Operand(Count(1)),
                        ),
                    ),
                    edge(
                        Navigation::Before,
                        Seal::Exists,
                        node(
                            vec![KindBits(K_LIT), KindBits(K_CALL)],
                            Vec::new(),
                            Vec::new(),
                            CaptureMode::Local,
                        ),
                    ),
                ],
                CaptureMode::Project,
            ),
            vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::NumericValue)),
                comparison: Comparison::Equal,
                right: MatchValue::Read(
                    Count(1),
                    MatchProperty::Fact(SyntaxProperty::NumericValue),
                ),
            }],
            MatchExtent::Single,
        ),
    ]
}

fn comprehensive_nearest_and_token_plans() -> Vec<MatchPlan> {
    vec![
        // 7: `Nearest` ancestor + `Count(1)` field child.
        plan(
            node(
                vec![KindBits(K_IDENT)],
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("shared_key")),
                }],
                vec![edge(
                    Navigation::Nearest,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_BLOCK), KindBits(K_BIN)],
                        Vec::new(),
                        vec![edge(
                            Navigation::Field(FieldCode(1)),
                            Seal::Count(Count(1)),
                            node(
                                vec![KindBits(K_IDENT)],
                                Vec::new(),
                                Vec::new(),
                                CaptureMode::Local,
                            ),
                        )],
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        // 8: Token-root clause with `Parent`.
        plan(
            elem(
                MatchElement::Token,
                vec![KindBits(K_TOK_OP), KindBits(K_TOK_PUNCT)],
                Vec::new(),
                vec![edge(
                    Navigation::Parent,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_BLOCK), KindBits(K_WRAP)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
    ]
}

/// Comprehensive multi-axis, multi-seal pack exercising `Exists`, `First`, `Last`, `Absent`,
/// `Count`, `MoreThan`, `Parent`, `Nearest`, `Ancestor`, `Descendant`, `After`, `Before`,
/// mixed tokens/nodes, `AncestorCount`, and multi-slot captures.
pub(in super::super) fn comprehensive_pack() -> Vec<MatchPlan> {
    let mut plans = comprehensive_anchor_and_descendant_plans();
    plans.extend(comprehensive_seal_plans());
    plans.extend(comprehensive_sibling_plans());
    plans.extend(comprehensive_nearest_and_token_plans());
    plans
}

/// Screened-only pack (every clause has a high-value literal or regex screen) for comparing
/// `AllScreenedPack` vs `UnscreenedPack` + `UnscreenedPackPruner`.
pub(in super::super) fn all_screened_pack() -> Vec<MatchPlan> {
    vec![
        plan(
            node(
                vec![KindBits(K_IDENT)],
                vec![StructuralTest::Source(WordText::from("alpha_fn"))],
                vec![edge(
                    Navigation::Parent,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_CALL), KindBits(K_BLOCK)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        plan(
            node(
                vec![KindBits(K_IDENT)],
                vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("rare_needle_xyz")),
                }],
                Vec::new(),
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        plan(
            node(
                vec![KindBits(K_CALL)],
                Vec::new(),
                vec![edge(
                    Navigation::Descendant,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_IDENT)],
                        vec![StructuralTest::Source(WordText::from("beta_fn"))],
                        Vec::new(),
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        plan(
            node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                vec![edge(
                    Navigation::Child,
                    Seal::Exists,
                    node(
                        vec![KindBits(K_IDENT)],
                        vec![StructuralTest::Source(WordText::from("shared_key"))],
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Span(Count(1)),
        ),
    ]
}

/// Paired `(keyed_plans, unkeyed_plans)` testing `After`, `Before`, and `Descendant` hash-keyed joins.
pub(in super::super) fn keyed_vs_unkeyed_pair() -> (Vec<MatchPlan>, Vec<MatchPlan>) {
    let make_pair = |root_kind: u16,
                     nav: Navigation,
                     target_kind: u16,
                     prop: MatchProperty,
                     extent: MatchExtent| {
        let keyed = plan(
            node(
                vec![KindBits(root_kind)],
                Vec::new(),
                vec![keyed_edge(
                    nav,
                    Seal::Exists,
                    EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: prop,
                    },
                    node(
                        vec![KindBits(target_kind)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            Vec::new(),
            extent,
        );
        let unkeyed = plan(
            node(
                vec![KindBits(root_kind)],
                Vec::new(),
                vec![edge(
                    nav,
                    Seal::Exists,
                    node(
                        vec![KindBits(target_kind)],
                        Vec::new(),
                        Vec::new(),
                        CaptureMode::Operand(Count(1)),
                    ),
                )],
                CaptureMode::Project,
            ),
            vec![MatchCondition {
                left: MatchValue::Read(Count(1), prop),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(0), prop),
            }],
            extent,
        );
        (keyed, unkeyed)
    };

    let pairs = [
        make_pair(
            K_IDENT,
            Navigation::After,
            K_IDENT,
            MatchProperty::Fact(SyntaxProperty::StaticName),
            MatchExtent::Single,
        ),
        make_pair(
            K_IDENT,
            Navigation::Before,
            K_IDENT,
            MatchProperty::Text,
            MatchExtent::Single,
        ),
        make_pair(
            K_IDENT,
            Navigation::After,
            K_LIT,
            MatchProperty::Fact(SyntaxProperty::QualifiedName),
            MatchExtent::Span(Count(1)),
        ),
        make_pair(
            K_BLOCK,
            Navigation::Descendant,
            K_IDENT,
            MatchProperty::Fact(SyntaxProperty::StaticName),
            MatchExtent::Single,
        ),
        make_pair(
            K_CALL,
            Navigation::Descendant,
            K_IDENT,
            MatchProperty::Text,
            MatchExtent::Span(Count(1)),
        ),
    ];
    let mut keyed = Vec::with_capacity(pairs.len());
    let mut unkeyed = Vec::with_capacity(pairs.len());
    for (keyed_plan, unkeyed_plan) in pairs {
        keyed.push(keyed_plan);
        unkeyed.push(unkeyed_plan);
    }
    (keyed, unkeyed)
}

fn root_inversion_pairs() -> ((MatchPlan, MatchPlan), (MatchPlan, MatchPlan)) {
    let top_down_project_child = plan(
        node(
            vec![KindBits(K_CALL)],
            vec![StructuralTest::Tag(vec![KindBits(K_OP_TAG_A)])],
            vec![edge(
                Navigation::Child,
                Seal::Exists,
                node(
                    vec![KindBits(K_IDENT)],
                    vec![StructuralTest::Source(WordText::from("alpha_fn"))],
                    Vec::new(),
                    CaptureMode::Project,
                ),
            )],
            CaptureMode::Local,
        ),
        Vec::new(),
        MatchExtent::Single,
    );
    let inverted_child_root = plan(
        node(
            vec![KindBits(K_IDENT)],
            vec![StructuralTest::Source(WordText::from("alpha_fn"))],
            vec![edge(
                Navigation::Parent,
                Seal::Exists,
                node(
                    vec![KindBits(K_CALL)],
                    vec![StructuralTest::Tag(vec![KindBits(K_OP_TAG_A)])],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
        MatchExtent::Single,
    );
    let top_down_project_parent = plan(
        node(
            vec![KindBits(K_CALL)],
            Vec::new(),
            vec![edge(
                Navigation::Child,
                Seal::Exists,
                node(
                    vec![KindBits(K_IDENT)],
                    vec![StructuralTest::Source(WordText::from("alpha_fn"))],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
        MatchExtent::Single,
    );
    let inverted_project_parent = plan(
        node(
            vec![KindBits(K_IDENT)],
            vec![StructuralTest::Source(WordText::from("alpha_fn"))],
            vec![edge(
                Navigation::Parent,
                Seal::Exists,
                node(
                    vec![KindBits(K_CALL)],
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Project,
                ),
            )],
            CaptureMode::Local,
        ),
        Vec::new(),
        MatchExtent::Single,
    );
    (
        (top_down_project_child, inverted_child_root),
        (top_down_project_parent, inverted_project_parent),
    )
}

fn conjunction_rewrite_pair() -> (MatchPlan, MatchPlan) {
    let fwd_edges = vec![
        edge(
            Navigation::Field(FieldCode(1)),
            Seal::Exists,
            node(
                vec![KindBits(K_IDENT)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
        edge(
            Navigation::Descendant,
            Seal::Absent,
            node(
                vec![KindBits(K_WRAP)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
        edge(
            Navigation::Ancestor,
            Seal::Exists,
            node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
    ];
    let rev_edges = vec![
        edge(
            Navigation::Ancestor,
            Seal::MoreThan(Count(0)),
            node(
                vec![KindBits(K_BLOCK)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
        edge(
            Navigation::Descendant,
            Seal::Count(Count(0)),
            node(
                vec![KindBits(K_WRAP)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
        edge(
            Navigation::Field(FieldCode(1)),
            Seal::MoreThan(Count(0)),
            node(
                vec![KindBits(K_IDENT)],
                Vec::new(),
                Vec::new(),
                CaptureMode::Local,
            ),
        ),
    ];
    (
        plan(
            node(
                vec![KindBits(K_CALL), KindBits(K_BIN)],
                Vec::new(),
                fwd_edges,
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
        plan(
            node(
                vec![KindBits(K_CALL), KindBits(K_BIN)],
                Vec::new(),
                rev_edges,
                CaptureMode::Project,
            ),
            Vec::new(),
            MatchExtent::Single,
        ),
    )
}

/// Paired `(top_down_plans, inverted_or_rewritten_plans)` serving as the direct plug-in template
/// for Tier 2A Root Inversion and Tier 3 Fused Decision-DAG equivalence verification.
pub(in super::super) fn root_inversion_and_rewrite_pair() -> (Vec<MatchPlan>, Vec<MatchPlan>) {
    let ((top_child, inv_child), (top_parent, inv_parent)) = root_inversion_pairs();
    let (conj_fwd, conj_rev) = conjunction_rewrite_pair();
    (
        vec![top_child, top_parent, conj_fwd],
        vec![inv_child, inv_parent, conj_rev],
    )
}
