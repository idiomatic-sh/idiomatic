//! Unit proofs for `CompilerService` lowering, pushdown, and static `EXPLAIN` profiling.

use super::factory;
use super::interface::CompilerServicePort;
use crate::direct_match::errors::DirectCompileError;
use instrumentation::Off;
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

fn check(subject: &impl CompilerServicePort) -> Result<(), DirectCompileError> {
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(7)],
                tests: vec![StructuralTest::OpSpelling(vec![WordText::from(
                    "==".to_owned(),
                )])],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::BindingReads)),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0_i64.into()),
            }],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };
    let program = subject.compile(&[], &[plan])?;
    assert_eq!(program.profile.rules, Count(1));
    assert_eq!(program.profile.clauses, Count(1));
    assert_eq!(program.profile.pushed_fact_predicates, Count(1));
    assert_eq!(program.profile.unpushed_fact_predicates, Count(0));
    Ok(())
}

#[test]
fn compiler_pushes_single_slot_fact_and_populates_explain_profile()
-> Result<(), DirectCompileError> {
    let compiler = factory::new(Off);
    check(&compiler)
}

#[test]
fn compiler_rejects_cyclic_edge_key() {
    let compiler = factory::new(Off);
    let plan = MatchPlan {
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
    assert_eq!(
        compiler.compile(&[], &[plan]).err(),
        Some(DirectCompileError::CyclicEdgeKey)
    );
}
