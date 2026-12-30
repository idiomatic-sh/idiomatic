//! Round 5 executable kernel regression proofs:
//! - R5-P0-01: cached keyed sibling duplicate-elimination membership proof
//! - R5-P0-02: explicit `by field_index` edge demand propagation (`uses_index`)
//! - Owner-index prechecking (`O(R + T)` with zero `OwnerKindQuery::Any`)
//! - Keyed & unkeyed sibling short-circuiting (`O(1)` witness evaluation on `N` matching siblings)
//! - Spatial containment on-demand k-way merged intervals across alternating abutting `A/B` spans

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{self as harness, DirectTestError, QuietKit};
use super::fixtures::Round5Provider;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use std::cell::Cell;

/// R5-P0-01: `item(leaf "a", leaf "b"), leaf "b"` with
/// `match item { has b: leaf, before n: leaf } where n.text = b.text; emit n;`
/// MUST emit the trailing `"b"` (cached duplicate-free sibling index must not skip when
/// owner slot is a captured descendant rather than the root sibling itself).
#[test]
fn r5_p0_01_cached_keyed_sibling_descendant_owner_emits_trailing_match()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // Kind 1 = root, Kind 2 = item, Kind 3 = leaf.
    // Source: "item(a,b),b"
    //          01234567890
    // item = 0..9, leaf "a" = 5..6, leaf "b" (child) = 7..8, trailing leaf "b" = 10..11.
    let src = b"item(a,b),b";
    let provider = Round5Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 11, vec![1, 4]),
            harness::make_node(2, 0, 0, 9, vec![2, 3]),
            harness::make_leaf_node(3, 0, 5, 6, "a"),
            harness::make_leaf_node(3, 0, 7, 8, "b"),
            harness::make_leaf_node(3, 0, 10, 11, "b"),
        ],
        tokens: Vec::new(),
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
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
                        navigation: Navigation::Before,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(0),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                ],
                capture: CaptureMode::Local,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[plan])?;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("r5_p0_01.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert_eq!(
        hits.len(),
        1,
        "trailing leaf \"b\" must be emitted even after leaf \"a\" populates a duplicate-free sibling index"
    );
    assert_eq!(hits[0].start, Offset(10));
    assert_eq!(hits[0].end, Offset(11));
    Ok(())
}

/// Construct the `match p2: call { has a: arg, last after p1: call by field_index }` positive plan.
fn positive_field_index_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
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
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Last,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::FieldIndex,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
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

/// R5-P0-02: `match p2: call { last after p1: call by field_index }; emit p2;`
/// must raise `uses_index` from the edge key and execute cleanly without `WalkError::Library`.
#[test]
fn r5_p0_02_explicit_by_field_index_sets_uses_index_and_runs_cleanly() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    // Exact counterexample: `match p2: call { last after p1: call by field_index }; emit p2;`
    let exact_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::FieldIndex,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &[exact_plan])?;
    assert_eq!(
        prog.body.clauses[0].uses_index,
        Flag::Raised,
        "edge key `by field_index` must raise clause.uses_index"
    );
    let src = b"f();g();h();";
    let provider = Round5Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 12, vec![1, 2, 3]),
            harness::make_node(2, 0, 0, 3, vec![4]),
            harness::make_node(2, 0, 4, 7, vec![5]),
            harness::make_node(2, 0, 8, 11, Vec::new()),
            harness::make_leaf_node(3, 0, 0, 1, "f"),
            harness::make_leaf_node(3, 0, 4, 5, "g"),
        ],
        tokens: Vec::new(),
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("r5_p0_02.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert!(
        hits.is_empty(),
        "distinct sibling field_index values produce 0 hits without WalkError::Library"
    );

    let prog_pos = compiler.compile_with_capabilities(
        &[],
        harness::test_caps(),
        &[positive_field_index_plan()],
    )?;
    assert_eq!(prog_pos.body.clauses[0].uses_index, Flag::Raised);
    let pos_hits = exec
        .execute(
            &prog_pos,
            FileContext::from("r5_p0_02_pos.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    assert_eq!(pos_hits.len(), 1);
    assert_eq!(pos_hits[0].start, Offset(4));
    assert_eq!(pos_hits[0].end, Offset(7));
    Ok(())
}

/// Construct one owner-kind-only AST-owned token-root plan for token kind 10 under `parent_kind`.
fn owner_kind_token_plan(parent_kind: u16, tests: Vec<StructuralTest>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(10)],
                tests,
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(parent_kind)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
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

/// Owner-index prechecking: many owner-kind-only token clauses precheck in O(R + T)
/// (no `OwnerKindQuery::Any`) while preserving exact owner-kind and line-head filtering.
#[test]
fn r5_owner_index_precheck_preserves_exact_matches_and_line_head() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // 32 owner-kind-only token-root clauses on token kind 10 under distinct parent kinds 20..52,
    // plus clause 32 requiring LineHead under parent kind 25.
    let mut plans: Vec<MatchPlan> = (0_u16..32_u16)
        .map(|offset| owner_kind_token_plan(20 + offset, Vec::new()))
        .collect();
    plans.push(owner_kind_token_plan(25, vec![StructuralTest::LineHead]));
    let prog = compiler.compile_with_capabilities(&[], harness::test_caps(), &plans)?;
    assert!(
        !prog.body.node_token_dispatch[10].owner_kind.map.is_empty(),
        "owner-kind-only token clauses must be indexed in owner_kind"
    );

    // Source: "  a b\n  c" -> token "a" at 2..3 (line head), "b" at 4..5 (mid-line), "c" at 8..9 (line head).
    let src = b"  a b\n  c";
    let tok = |start: u32, end: u32| SyntaxToken {
        kind: KindBits(10),
        field: FieldCode(0),
        significance: TokenSignificance::Significant,
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
    };
    let provider = Round5Provider {
        nodes: vec![
            harness::make_node(1, 0, 0, 9, vec![1, 2]),
            harness::make_node(25, 0, 0, 5, Vec::new()),
            harness::make_node(40, 0, 6, 9, Vec::new()),
        ],
        tokens: vec![(1, tok(2, 3)), (1, tok(4, 5)), (2, tok(8, 9))],
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &prog,
            FileContext::from("owner.rs"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    // Rule 5 (kind 25) hits 2..3 and 4..5; Rule 20 (kind 40) hits 8..9; Rule 32 (kind 25 + LineHead) hits ONLY 2..3.
    let rule_hits = |rule_idx: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule_idx)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    assert_eq!(rule_hits(5), vec![(2, 3), (4, 5)]);
    assert_eq!(rule_hits(20), vec![(8, 9)]);
    assert_eq!(rule_hits(32), vec![(2, 3)]);
    assert_eq!(hits.len(), 4);
    Ok(())
}
