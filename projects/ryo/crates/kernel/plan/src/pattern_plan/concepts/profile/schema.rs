//! Static EXPLAIN cost profile rollups for `MatchPlan`.
use crate::pattern_plan::types::{
    Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Navigation, PlanProfile, Series, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::SyntaxProperty;

/// Structural edge/test counts rolled up from one `StructuralMatch` tree.
struct ShapeProfile(PlanProfile);

/// Count of regex predicates inside one list of structural tests.
struct RegexTestCount(usize);

impl From<&[StructuralTest]> for RegexTestCount {
    fn from(tests: &[StructuralTest]) -> Self {
        Self(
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
}

/// Worklist item for flat iterative traversal of a `StructuralMatch` tree.
enum ProfileWork<'a> {
    /// Count shape-level regex tests and schedule outgoing edges.
    Shape(&'a StructuralMatch),
    /// Count edge-level metrics and schedule the edge target.
    Edge(&'a StructuralEdge),
}

impl From<&StructuralMatch> for ShapeProfile {
    fn from(root: &StructuralMatch) -> Self {
        let mut out = PlanProfile::empty();
        let mut work = vec![ProfileWork::Shape(root)];
        while let Some(item) = work.pop() {
            match item {
                ProfileWork::Shape(shape) => {
                    out.regex_predicates.0 += RegexTestCount::from(shape.tests.as_slice()).0;
                    work.extend(shape.edges.iter().map(ProfileWork::Edge));
                }
                ProfileWork::Edge(edge) => {
                    if let EdgePath::ThroughAny(branches) = &edge.through {
                        out.regex_predicates.0 += branches
                            .iter()
                            .map(|branch| RegexTestCount::from(branch.tests.as_slice()).0)
                            .sum::<usize>();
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
        Self(out)
    }
}

/// Condition-level semantic/flow/window/regex counters for one `MatchCondition`.
struct ConditionProfile {
    /// Whether the condition reads semantic, binding, scope, or qualified facts.
    semantic: usize,
    /// Whether the condition reads control-flow facts or path reachability.
    flow: usize,
    /// Whether the condition reads a window aggregate.
    window: usize,
    /// Whether the condition compares via regex.
    regex: usize,
}

/// Cost category of a `SyntaxProperty` fact read for EXPLAIN profiling.
enum FactProfileKind {
    /// Control-flow property or path reachability.
    Flow,
    /// Semantic, binding, scope, or qualified-name property.
    Semantic,
    /// Pure AST-local or lexical property.
    Local,
}

impl From<SyntaxProperty> for FactProfileKind {
    fn from(prop: SyntaxProperty) -> Self {
        match prop {
            SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn => Self::Flow,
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
            | SyntaxProperty::ScopeId => Self::Semantic,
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
            | SyntaxProperty::PatternIssue => Self::Local,
        }
    }
}

impl From<&MatchCondition> for ConditionProfile {
    fn from(cond: &MatchCondition) -> Self {
        let regex = usize::from(matches!(
            cond.comparison,
            Comparison::Matches | Comparison::Excludes
        ));
        let mut stack = vec![&cond.left, &cond.right];
        let mut semantic = 0_usize;
        let mut flow = 0_usize;
        let mut window = 0_usize;
        while let Some(val) = stack.pop() {
            match val {
                MatchValue::Path(_) => flow = 1,
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    window = 1;
                    if let Series::Value(inner) = series {
                        stack.push(inner);
                    }
                }
                MatchValue::FirstInFile(src)
                | MatchValue::PrevInFile(src)
                | MatchValue::PriorCountInFile(src)
                | MatchValue::CountInFile(src) => {
                    window = 1;
                    stack.push(src);
                }
                MatchValue::Read(_, MatchProperty::Fact(prop)) => {
                    match FactProfileKind::from(*prop) {
                        FactProfileKind::Flow => flow = 1,
                        FactProfileKind::Semantic => semantic = 1,
                        FactProfileKind::Local => {}
                    }
                }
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
        Self {
            semantic,
            flow,
            window,
            regex,
        }
    }
}

impl From<&MatchPlan> for PlanProfile {
    fn from(plan: &MatchPlan) -> Self {
        let mut out = Self::empty();
        for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
            out.clauses.0 += 1;
            if clause.root.element != MatchElement::Node {
                out.token_root_clauses.0 += 1;
            }
            out.or_groups.0 += clause.or_groups.len();
            let ShapeProfile(shape) = ShapeProfile::from(&clause.root);
            out.descendant_edges.0 += shape.descendant_edges.0;
            out.ancestor_edges.0 += shape.ancestor_edges.0;
            out.unkeyed_sibling_edges.0 += shape.unkeyed_sibling_edges.0;
            out.keyed_sibling_edges.0 += shape.keyed_sibling_edges.0;
            out.token_edges.0 += shape.token_edges.0;
            out.regex_predicates.0 += shape.regex_predicates.0;
        }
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
            let cp = ConditionProfile::from(cond);
            out.semantic_conditions.0 += cp.semantic;
            out.flow_conditions.0 += cp.flow;
            out.window_conditions.0 += cp.window;
            out.regex_predicates.0 += cp.regex;
        }
        out
    }
}
