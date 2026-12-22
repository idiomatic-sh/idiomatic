//! Bind structural patterns to a single provider's closed vocabulary.
use super::constants as words;
use super::interface::PatternPlanServicePort;
use super::types::{
    CaptureMode, Comparison, EdgePath, EmissionPolicy, MatchCondition, MatchElement, MatchExtent,
    MatchPlan, MatchProperty, MatchValue, Navigation, PatternFault, PolicyRequest, Seal,
    StructuralEdge, StructuralMatch, StructuralTest, Wrapper,
};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{KindVocabulary, SuppressionKind, SyntaxProperty};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    CaptureName, ElementClass, MatchRule, NodeProperty, PatternAxis, PatternEdge, PatternHead,
    PatternPath, Quantifier, WrittenComparison, WrittenExtent, WrittenPattern, WrittenSuppression,
    WrittenValue,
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
    /// Captures read by the terminal.
    names: Vec<WordText>,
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
        let mut declarations = HashSet::new();
        for name in rule
            .patterns
            .iter()
            .map(|def| &def.name)
            .chain(rule.steps.iter().map(|def| &def.name))
        {
            if !declarations.insert(name) {
                return Err(PatternFault::Duplicate(name.clone()));
            }
        }
        let mut names = vec![rule.emit.clone()];
        let extent = match &rule.extent {
            WrittenExtent::Single => MatchExtent::Single,
            WrittenExtent::Span(other) => MatchExtent::Span(slot(&mut names, other)),
            WrittenExtent::Gap(other) => MatchExtent::Gap(slot(&mut names, other)),
        };
        let conditions = rule
            .conditions
            .iter()
            .map(|test| condition(test, &mut names))
            .collect::<Result<Vec<_>, _>>()?;
        let mut scope = Resolution {
            names,
            rule: &rule,
            vocabulary,
            node_count,
            bound: HashSet::new(),
            active: HashSet::new(),
        };
        let root = resolve_shape(&mut scope, &rule.root)?;
        if let Some(missing) = scope.names.iter().find(|name| !scope.bound.contains(*name)) {
            return Err(PatternFault::Binding(missing.clone()));
        }
        Ok(MatchPlan {
            root,
            extent,
            conditions,
            suppression: match rule.suppression {
                WrittenSuppression::Unconditional => EmissionPolicy::Unconditional,
                WrittenSuppression::Call(call) => EmissionPolicy::Suppress(PolicyRequest {
                    kind: match call.name.as_ref() {
                        words::ATTRIBUTES => SuppressionKind::Attributes,
                        _ => return Err(PatternFault::Suppression(call.name)),
                    },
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
        PatternAxis::Ancestor => Navigation::Ancestor,
        PatternAxis::Before => Navigation::Before,
        PatternAxis::Next => Navigation::Next,
        PatternAxis::Prev => Navigation::Prev,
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
    let target = resolve_shape(scope, &edge.target)?;
    if matches!(seal, Seal::Absent | Seal::Count(_) | Seal::MoreThan(_))
        && let Some(index) = first_capture(&target)
    {
        return Err(PatternFault::Binding(
            scope
                .names
                .get(usize::from(index))
                .ok_or(PatternFault::Element)?
                .clone(),
        ));
    }
    Ok(StructuralEdge {
        navigation,
        through,
        seal,
        target,
    })
}

/// Identify the first escaping capture inside a reduction.
fn first_capture(shape: &StructuralMatch) -> Option<Count> {
    match shape.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(index) => Some(index),
        CaptureMode::Local => shape
            .edges
            .iter()
            .find_map(|edge| first_capture(&edge.target)),
    }
}

/// Expand wildcard alternatives only inside their declared element class.
fn resolve_kinds(
    scope: &Resolution<'_>,
    class: ElementClass,
    words: &[WordText],
) -> Result<Vec<KindBits>, PatternFault> {
    let mut kinds = Vec::new();
    for word in words {
        if word.as_ref() == words::WILDCARD {
            let boundary = usize::from(scope.node_count);
            let range = match class {
                ElementClass::Node => 0..boundary,
                ElementClass::Token => boundary..scope.vocabulary.kinds.len(),
            };
            for index in range {
                kinds.push(KindBits::from(
                    u16::try_from(index).map_err(|_error| PatternFault::Range)?,
                ));
            }
            continue;
        }
        let kind = resolve_kind(scope, word)?;
        if (usize::from(u16::from(kind)) < usize::from(scope.node_count))
            != (class == ElementClass::Node)
        {
            return Err(PatternFault::Element);
        }
        kinds.push(kind);
    }
    kinds.sort_unstable();
    kinds.dedup();
    Ok(kinds)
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
            let kinds = resolve_kinds(scope, tree.class, words)?;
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
        if let Some(index) = scope.names.iter().position(|other| other == name) {
            if shape.capture != CaptureMode::Local {
                return Err(PatternFault::Duplicate(name.clone()));
            }
            shape.capture = if index == 0 {
                CaptureMode::Project
            } else {
                CaptureMode::Operand(index.into())
            };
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
            NodeProperty::Capture(word) if shape.capture != CaptureMode::Local => {
                StructuralTest::Capture(word.clone())
            }
            NodeProperty::Source(bytes) | NodeProperty::Text(bytes) => {
                StructuralTest::Source(bytes.clone())
            }
            NodeProperty::Op(word) if !token => StructuralTest::Tag(resolve_kind(scope, word)?),
            NodeProperty::StartLine(value) => StructuralTest::Line(count(*value)?),
            NodeProperty::Capture(_) | NodeProperty::Op(_) => {
                return Err(PatternFault::Element);
            }
        });
    }
    for edge in &tree.edges {
        if token
            && matches!(
                edge.axis,
                PatternAxis::Field(_) | PatternAxis::Has | PatternAxis::Contains
            )
        {
            return Err(PatternFault::Element);
        }
        shape.edges.push(resolve_edge(scope, edge)?);
    }
    Ok(shape)
}

/// Assign dense slots only to values live at the projection.
fn slot(names: &mut Vec<WordText>, name: &WordText) -> Count {
    if let Some(index) = names.iter().position(|other| other == name) {
        return index.into();
    }
    names.push(name.clone());
    (names.len() - 1).into()
}

/// Scalar domains are checked before visiting any file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Domain {
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
}

/// Determine a scalar's domain without inspecting data.
fn domain(value: &MatchValue) -> Domain {
    match value {
        MatchValue::Bytes(_)
        | MatchValue::Read(
            _,
            MatchProperty::Text
            | MatchProperty::Fact(
                SyntaxProperty::ExpressionKey
                | SyntaxProperty::NumericDigits
                | SyntaxProperty::NumericSuffix
                | SyntaxProperty::StringDecoded
                | SyntaxProperty::DecorationTarget
                | SyntaxProperty::DecorationArguments,
            ),
        )
        | MatchValue::Between(_, _)
        | MatchValue::StripPrefix(_, _) => Domain::Text,
        MatchValue::Number(_)
        | MatchValue::Read(_, _)
        | MatchValue::Add(_, _)
        | MatchValue::Subtract(_, _) => Domain::Number,
    }
}

/// Bind and type-check a scalar expression.
fn scalar(value: &WrittenValue, names: &mut Vec<WordText>) -> Result<MatchValue, PatternFault> {
    Ok(match value {
        WrittenValue::Bytes(text) => MatchValue::Bytes(text.clone()),
        WrittenValue::Number(number) => MatchValue::Number(*number),
        WrittenValue::Property(name, word) => MatchValue::Read(
            slot(names, name),
            match word.as_ref() {
                words::TEXT | words::SOURCE => MatchProperty::Text,
                words::LINE | words::START_LINE => MatchProperty::Line,
                words::END_LINE => MatchProperty::EndLine,
                words::START => MatchProperty::Start,
                words::END => MatchProperty::End,
                words::COLUMN => MatchProperty::Column,
                words::EXPRESSION_KEY => MatchProperty::Fact(SyntaxProperty::ExpressionKey),
                words::EXPRESSION_PURE => MatchProperty::Fact(SyntaxProperty::ExpressionPure),
                words::NUMERIC_RADIX => MatchProperty::Fact(SyntaxProperty::NumericRadix),
                words::NUMERIC_VALUE => MatchProperty::Fact(SyntaxProperty::NumericValue),
                words::NUMERIC_DIGITS => MatchProperty::Fact(SyntaxProperty::NumericDigits),
                words::NUMERIC_SUFFIX => MatchProperty::Fact(SyntaxProperty::NumericSuffix),
                words::NUMERIC_FLOAT => MatchProperty::Fact(SyntaxProperty::NumericFloat),
                words::NUMERIC_WIDTH => MatchProperty::Fact(SyntaxProperty::NumericWidth),
                words::STRING_DECODED => MatchProperty::Fact(SyntaxProperty::StringDecoded),
                words::STRING_RAW => MatchProperty::Fact(SyntaxProperty::StringRaw),
                words::STRING_ESCAPED => MatchProperty::Fact(SyntaxProperty::StringEscaped),
                words::DECORATION_TARGET => MatchProperty::Fact(SyntaxProperty::DecorationTarget),
                words::DECORATION_ARGUMENTS => {
                    MatchProperty::Fact(SyntaxProperty::DecorationArguments)
                }
                _ => return Err(PatternFault::Element),
            },
        ),
        WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
            let left = Box::new(scalar(lhs, names)?);
            let right = Box::new(scalar(rhs, names)?);
            if domain(&left) != Domain::Number || domain(&right) != Domain::Number {
                return Err(PatternFault::Element);
            }
            if matches!(value, WrittenValue::Add(..)) {
                MatchValue::Add(left, right)
            } else {
                MatchValue::Subtract(left, right)
            }
        }
        WrittenValue::Call(function, args) => match (function.as_ref(), args.as_slice()) {
            (
                words::BETWEEN,
                [
                    WrittenValue::Property(lhs, first),
                    WrittenValue::Property(rhs, last),
                ],
            ) if first.as_ref() == words::TEXT && last.as_ref() == words::TEXT => {
                MatchValue::Between(slot(names, lhs), slot(names, rhs))
            }
            (words::STRIP_PREFIX, [source, WrittenValue::Bytes(prefix)]) => {
                let input = scalar(source, names)?;
                if domain(&input) != Domain::Text {
                    return Err(PatternFault::Element);
                }
                MatchValue::StripPrefix(Box::new(input), prefix.clone())
            }
            _ => return Err(PatternFault::Element),
        },
    })
}

/// Resolve both operands and reject ill-typed comparisons.
fn condition(
    test: &WrittenComparison,
    names: &mut Vec<WordText>,
) -> Result<MatchCondition, PatternFault> {
    let left = scalar(&test.left, names)?;
    let right = scalar(&test.right, names)?;
    if domain(&left) != domain(&right) {
        return Err(PatternFault::Element);
    }
    let comparison = match test.operator.as_ref() {
        words::EQUAL => Comparison::Equal,
        words::UNEQUAL => Comparison::Unequal,
        words::LESS => Comparison::Less,
        words::AT_MOST => Comparison::AtMost,
        words::GREATER => Comparison::Greater,
        words::AT_LEAST => Comparison::AtLeast,
        words::MATCHES if matches!(right, MatchValue::Bytes(_)) => Comparison::Matches,
        words::EXCLUDES if matches!(right, MatchValue::Bytes(_)) => Comparison::Excludes,
        _ => return Err(PatternFault::Element),
    };
    Ok(MatchCondition {
        left,
        comparison,
        right,
    })
}
