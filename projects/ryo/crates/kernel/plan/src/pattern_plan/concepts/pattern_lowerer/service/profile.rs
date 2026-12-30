//! Static EXPLAIN cost profile rollups for `MatchPlan`.

use super::super::types::{ConditionProfile, FactProfileKind, ProfileWork};
use crate::pattern_plan::types::{
    Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Navigation, PlanProfile, Series, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_table::table::types::Count;

/// Count regex predicates inside one list of structural tests.
fn count_regex_tests(tests: &[StructuralTest]) -> Count {
    Count(
        tests
            .iter()
            .filter(|test| {
                matches!(
                    test,
                    StructuralTest::Matches(_)
                        | StructuralTest::Excludes(_)
                        | StructuralTest::Capture(_)
                        | StructuralTest::Fact {
                            comparison: Comparison::Matches | Comparison::Excludes,
                            ..
                        }
                )
            })
            .count(),
    )
}

/// Classify a `SyntaxProperty` into its EXPLAIN cost bucket.
fn classify_fact(prop: SyntaxProperty) -> FactProfileKind {
    match prop {
        SyntaxProperty::FlowPath
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn => FactProfileKind::Flow,
        SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId => FactProfileKind::Semantic,
        SyntaxProperty::StaticName
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => FactProfileKind::Local,
    }
}

/// Roll up structural edge and test metrics from one `StructuralMatch` using a reusable worklist.
pub(super) fn profile_shape<'a>(
    root: &'a StructuralMatch,
    work: &mut Vec<ProfileWork<'a>>,
) -> PlanProfile {
    let mut out = PlanProfile::empty();
    work.clear();
    work.shrink_to(64_usize);
    work.push(ProfileWork::Shape(root));
    while let Some(item) = work.pop() {
        match item {
            ProfileWork::Shape(shape) => {
                out.regex_predicates.0 += count_regex_tests(shape.tests.as_slice()).0;
                work.extend(shape.edges.iter().map(ProfileWork::Edge));
            }
            ProfileWork::Edge(edge) => {
                if let EdgePath::ThroughAny(branches) = &edge.through {
                    let mut branch_regexes = Count::ZERO;
                    branches.iter().for_each(|branch| {
                        branch_regexes.0 += count_regex_tests(branch.tests.as_slice()).0;
                    });
                    out.regex_predicates.0 += branch_regexes.0;
                }
                match edge.navigation {
                    Navigation::Descendant => out.descendant_edges.0 += 1,
                    Navigation::Ancestor | Navigation::Nearest => out.ancestor_edges.0 += 1,
                    Navigation::After | Navigation::Before => {
                        if edge.key == EdgeKey::Unkeyed {
                            out.unkeyed_sibling_edges.0 += 1;
                        } else {
                            out.keyed_sibling_edges.0 += 1;
                        }
                    }
                    Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading => out.token_edges.0 += 1,
                    Navigation::Field(_)
                    | Navigation::Child
                    | Navigation::Parent
                    | Navigation::Declaration
                    | Navigation::Shadowed => {
                        if edge.target.element != MatchElement::Node {
                            out.token_edges.0 += 1;
                        }
                    }
                }
                work.push(ProfileWork::Shape(&edge.target));
            }
        }
    }
    out
}

/// Compute condition-level semantic/flow/window/regex counters using a reusable value stack.
pub(super) fn profile_condition<'a>(
    cond: &'a MatchCondition,
    stack: &mut Vec<&'a MatchValue>,
) -> ConditionProfile {
    let regex = Count(usize::from(matches!(
        cond.comparison,
        Comparison::Matches | Comparison::Excludes
    )));
    stack.clear();
    stack.shrink_to(64_usize);
    stack.push(&cond.left);
    stack.push(&cond.right);
    let mut semantic = Count::ZERO;
    let mut flow = Count::ZERO;
    let mut window = Count::ZERO;
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::Path(_) => flow = Count(1),
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                window = Count(1);
                if let Series::Value(inner) = series {
                    stack.push(inner);
                }
            }
            MatchValue::FirstInFile(src)
            | MatchValue::PrevInFile(src)
            | MatchValue::PriorCountInFile(src)
            | MatchValue::CountInFile(src) => {
                window = Count(1);
                stack.push(src);
            }
            MatchValue::Read(_, MatchProperty::Fact(prop)) => match classify_fact(*prop) {
                FactProfileKind::Flow => flow = Count(1),
                FactProfileKind::Semantic => semantic = Count(1),
                FactProfileKind::Local => {}
            },
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::StripPrefix(src, _)
            | MatchValue::StripSuffix(src, _)
            | MatchValue::Lower(src)
            | MatchValue::NaturalKey(src)
            | MatchValue::CharLen(src)
            | MatchValue::CountMatches(src, _)
            | MatchValue::DistinctMatches(src, _) => stack.push(src),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Read(_, _)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(_, _)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(_, _)
            | MatchValue::ChildCount(_, _) => {}
        }
    }
    ConditionProfile {
        semantic,
        flow,
        window,
        regex,
    }
}

/// Compute the static EXPLAIN cost profile for a lowered `MatchPlan`.
pub(super) fn explain_plan(plan: &MatchPlan) -> PlanProfile {
    let mut out = PlanProfile::empty();
    let mut shape_work = Vec::with_capacity(16_usize);
    for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
        out.clauses.0 += 1;
        if clause.root.element != MatchElement::Node {
            out.token_root_clauses.0 += 1;
        }
        out.or_groups.0 += clause.or_groups.len();
        let shape = profile_shape(&clause.root, &mut shape_work);
        out.descendant_edges.0 += shape.descendant_edges.0;
        out.ancestor_edges.0 += shape.ancestor_edges.0;
        out.unkeyed_sibling_edges.0 += shape.unkeyed_sibling_edges.0;
        out.keyed_sibling_edges.0 += shape.keyed_sibling_edges.0;
        out.token_edges.0 += shape.token_edges.0;
        out.regex_predicates.0 += shape.regex_predicates.0;
    }
    let mut val_stack = Vec::with_capacity(16_usize);
    let all_conds = std::iter::once(&plan.first)
        .chain(&plan.alternatives)
        .flat_map(|clause| {
            clause.conditions.iter().chain(
                clause
                    .or_groups
                    .iter()
                    .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
            )
        });
    for cond in all_conds {
        let cp = profile_condition(cond, &mut val_stack);
        out.semantic_conditions.0 += cp.semantic.0;
        out.flow_conditions.0 += cp.flow.0;
        out.window_conditions.0 += cp.window.0;
        out.regex_predicates.0 += cp.regex.0;
    }
    out
}
