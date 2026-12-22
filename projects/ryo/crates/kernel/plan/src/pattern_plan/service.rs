//! Bind structural patterns to a single provider's closed vocabulary.
use super::interface::PatternPlanServicePort;
use super::types::{
    CaptureMode, EdgePath, EmissionPolicy, MatchElement, MatchPlan, Navigation, PatternFault,
    PolicyRequest, Seal, StructuralEdge, StructuralMatch, StructuralTest, Wrapper,
};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    CaptureName, ElementClass, MatchRule, NodeProperty, PatternAxis, PatternEdge, PatternHead,
    PatternPath, Quantifier, WrittenPattern, WrittenSuppression,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use std::collections::HashSet;

/// Structural compiler with a selected lexical front end.
pub(super) struct PatternPlanService<P, I> {
    /// Parses definitions and scoped expressions.
    parser: P,
    /// Measures planning once per rule.
    instruments: I,
}
impl<P, I> PatternPlanService<P, I>
where
    I: Instruments,
{
    /// Bind the selected parser dependencies and instrumentation.
    pub(super) const fn new(parser: P, instruments: I) -> Self {
        Self {
            parser,
            instruments,
        }
    }
}

/// Resolution state for one rule.
struct Resolution<'a> {
    /// Original parsed definitions.
    rule: &'a MatchRule,
    /// Provider supplying all numeric coordinates.
    vocabulary: &'a KindVocabulary,
    /// Beginning of the token range.
    node_count: Count,
    /// Captured variables.
    bound: HashSet<WordText>,
    /// Pattern definitions currently being resolved.
    active: HashSet<WordText>,
}

impl<P, I> PatternPlanServicePort for PatternPlanService<P, I>
where
    P: PatternServicePort,
    I: Instruments,
{
    fn lower(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
    ) -> Result<MatchPlan, PatternFault> {
        let _span = self.instruments.span(module_path!().into());
        let rule = self.parser.parse(source).map_err(PatternFault::Syntax)?;
        let mut names = HashSet::new();
        for name in rule
            .patterns
            .iter()
            .map(|def| &def.name)
            .chain(rule.steps.iter().map(|def| &def.name))
        {
            if !names.insert(name) {
                return Err(PatternFault::Duplicate(name.clone()));
            }
        }
        let mut scope = Resolution {
            rule: &rule,
            vocabulary,
            node_count,
            bound: HashSet::new(),
            active: HashSet::new(),
        };
        let root = resolve_shape(&mut scope, &rule.root)?;
        if !scope.bound.contains(&rule.emit) {
            return Err(PatternFault::Binding(rule.emit));
        }
        Ok(MatchPlan {
            root,
            suppression: match rule.suppression {
                WrittenSuppression::Unconditional => EmissionPolicy::Unconditional,
                WrittenSuppression::Call(call) => EmissionPolicy::Suppress(PolicyRequest {
                    name: call.name,
                    argument: call.argument,
                }),
            },
        })
    }
}

/// Reject negative values and architecture-dependent overflow.
fn count(value: Integer) -> Result<Count, PatternFault> {
    usize::try_from(i64::from(value))
        .map(Count::from)
        .map_err(|_error| PatternFault::Range)
}

/// Resolve exact spelling without interning.
fn resolve_kind(scope: &Resolution<'_>, word: &WordText) -> Result<KindBits, PatternFault> {
    let index = scope
        .vocabulary
        .kinds
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Kind(word.clone()))?;
    Ok(KindBits::from(
        u16::try_from(index).map_err(|_error| PatternFault::Range)?,
    ))
}

/// Resolve only edge-role spellings.
fn resolve_field(scope: &Resolution<'_>, word: &WordText) -> Result<FieldCode, PatternFault> {
    let index = scope
        .vocabulary
        .fields
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Field(word.clone()))?;
    Ok(FieldCode::from(
        u16::try_from(index).map_err(|_error| PatternFault::Range)?,
    ))
}

/// Resolve an independently reusable step.
fn resolve_wrapper(scope: &Resolution<'_>, name: &WordText) -> Result<Wrapper, PatternFault> {
    let step = scope
        .rule
        .steps
        .iter()
        .find(|def| def.name == *name)
        .ok_or_else(|| PatternFault::Definition(name.clone()))?;
    Ok(Wrapper {
        kind: resolve_kind(scope, &step.body.kind)?,
        field: resolve_field(scope, &step.body.field)?,
    })
}

/// Seal the subquery in its parent's scope.
fn resolve_edge(
    scope: &mut Resolution<'_>,
    edge: &PatternEdge,
) -> Result<StructuralEdge, PatternFault> {
    let navigation = match &edge.axis {
        PatternAxis::Field(name) => Navigation::Field(resolve_field(scope, name)?),
        PatternAxis::Has => Navigation::Child,
        PatternAxis::Contains => Navigation::Descendant,
        PatternAxis::Nearest => Navigation::Nearest,
        PatternAxis::After => Navigation::After,
    };
    let seal = match edge.seal {
        Quantifier::First => Seal::First,
        Quantifier::Last => Seal::Last,
        Quantifier::Exists => Seal::Exists,
        Quantifier::Absent => Seal::Absent,
        Quantifier::Count(value) => Seal::Count(count(value)?),
        Quantifier::MoreThan(value) => Seal::MoreThan(count(value)?),
    };
    let through = match &edge.through {
        PatternPath::Direct => EdgePath::Direct,
        PatternPath::Through(name) => EdgePath::Through(resolve_wrapper(scope, name)?),
    };
    let projected = scope.bound.contains(&scope.rule.emit);
    let target = resolve_shape(scope, &edge.target)?;
    if !projected
        && scope.bound.contains(&scope.rule.emit)
        && matches!(seal, Seal::Absent | Seal::Count(_) | Seal::MoreThan(_))
    {
        return Err(PatternFault::Binding(scope.rule.emit.clone()));
    }
    Ok(StructuralEdge {
        navigation,
        through,
        seal,
        target,
    })
}

/// Resolve a typed structural pattern without creating relational operators.
fn resolve_shape(
    scope: &mut Resolution<'_>,
    tree: &WrittenPattern,
) -> Result<StructuralMatch, PatternFault> {
    let mut shape = match &tree.head {
        PatternHead::Reference(name) => {
            if !scope.active.insert(name.clone()) {
                return Err(PatternFault::Definition(name.clone()));
            }
            let definition = scope
                .rule
                .patterns
                .iter()
                .find(|def| def.name == *name)
                .ok_or_else(|| PatternFault::Definition(name.clone()))?;
            let body = resolve_shape(scope, &definition.body)?;
            let _removed = scope.active.remove(name);
            body
        }
        PatternHead::Kinds(words) => {
            let mut kinds = Vec::new();
            for word in words {
                let kind = resolve_kind(scope, word)?;
                if (usize::from(u16::from(kind)) < usize::from(scope.node_count))
                    != (tree.class == ElementClass::Node)
                {
                    return Err(PatternFault::Element);
                }
                kinds.push(kind);
            }
            kinds.sort_unstable();
            kinds.dedup();
            StructuralMatch {
                element: match tree.class {
                    ElementClass::Node => MatchElement::Node,
                    ElementClass::Token => MatchElement::Token,
                },
                kinds,
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Local,
            }
        }
    };
    if let CaptureName::Named(name) = &tree.bind {
        if !scope.bound.insert(name.clone()) {
            return Err(PatternFault::Duplicate(name.clone()));
        }
        if *name == scope.rule.emit {
            shape.capture = CaptureMode::Project;
        }
    }
    let token = shape
        .kinds
        .iter()
        .all(|kind| usize::from(u16::from(*kind)) >= usize::from(scope.node_count));
    for test in &tree.properties {
        shape.tests.push(match test {
            NodeProperty::Matches(word) => StructuralTest::Matches(word.clone()),
            NodeProperty::Excludes(word) => StructuralTest::Excludes(word.clone()),
            NodeProperty::Capture(word) if shape.capture == CaptureMode::Project => {
                StructuralTest::Capture(word.clone())
            }
            NodeProperty::Source(bytes) => StructuralTest::Source(bytes.clone()),
            NodeProperty::Text(bytes) if token => StructuralTest::Source(bytes.clone()),
            NodeProperty::Op(word) if !token => StructuralTest::Tag(resolve_kind(scope, word)?),
            NodeProperty::StartLine(value) => StructuralTest::Line(count(*value)?),
            NodeProperty::Capture(_) | NodeProperty::Text(_) | NodeProperty::Op(_) => {
                return Err(PatternFault::Element);
            }
        });
    }
    for edge in &tree.edges {
        if token && !matches!(edge.axis, PatternAxis::Nearest | PatternAxis::After) {
            return Err(PatternFault::Element);
        }
        shape.edges.push(resolve_edge(scope, edge)?);
    }
    Ok(shape)
}
