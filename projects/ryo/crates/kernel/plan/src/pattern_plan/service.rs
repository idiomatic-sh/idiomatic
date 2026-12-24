//! Bind structural patterns to a single provider's closed vocabulary.
use super::constants as words;
use super::interface::PatternPlanServicePort;
use super::schema::{
    DescendantScans, LeafKind, ScalarDomain, SlotPresence, is_indexable_key, validate_op_spellings,
};
use super::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation, PatternFault,
    PolicyRequest, PolicyScope, Seal, Series, StructuralEdge, StructuralMatch, StructuralTest,
    Wrapper,
};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{KindVocabulary, SuppressionKind, SyntaxProperty};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    CaptureName, ElementClass, MatchRule, NodeProperty, PathQuery, PatternAxis, PatternEdge,
    PatternEdgeKey, PatternHead, PatternPath, Quantifier, WrittenClause, WrittenComparison,
    WrittenExtent, WrittenPattern, WrittenSuppression, WrittenValue,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use std::collections::HashSet;
use std::ops::ControlFlow;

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
        let bind = |clause: &WrittenClause| bind_clause(&rule, clause, vocabulary, node_count);
        let plan = MatchPlan {
            first: bind(&rule.first)?,
            alternatives: rule
                .alternatives
                .iter()
                .map(bind)
                .collect::<Result<_, _>>()?,
        };
        for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
            let _scans = DescendantScans::try_from((&clause.root, vocabulary))?;
        }
        Ok(plan)
    }
}

/// Bind a closed grammar or catalog column.
fn property(word: &WordText) -> Result<MatchProperty, PatternFault> {
    Ok(match word.as_ref() {
        words::TEXT | words::SOURCE => MatchProperty::Text,
        words::LINE | words::START_LINE => MatchProperty::Line,
        words::END_LINE => MatchProperty::EndLine,
        words::START => MatchProperty::Start,
        words::END => MatchProperty::End,
        words::COLUMN => MatchProperty::Column,
        words::FIELD_INDEX => MatchProperty::FieldIndex,
        words::EXPRESSION_KEY => MatchProperty::Fact(SyntaxProperty::ExpressionKey),
        words::EXPRESSION_PURE => MatchProperty::Fact(SyntaxProperty::ExpressionPure),
        words::NUMERIC_RADIX => MatchProperty::Fact(SyntaxProperty::NumericRadix),
        words::NUMERIC_VALUE => MatchProperty::Fact(SyntaxProperty::NumericValue),
        words::NUMERIC_DIGITS => MatchProperty::Fact(SyntaxProperty::NumericDigits),
        words::NUMERIC_SUFFIX => MatchProperty::Fact(SyntaxProperty::NumericSuffix),
        words::NUMERIC_FLOAT => MatchProperty::Fact(SyntaxProperty::NumericFloat),
        words::NUMERIC_INTEGER_GROUP => MatchProperty::Fact(SyntaxProperty::NumericIntegerGroup),
        words::NUMERIC_FRACTION_GROUP => MatchProperty::Fact(SyntaxProperty::NumericFractionGroup),
        words::NUMERIC_INTEGER_LENGTH => MatchProperty::Fact(SyntaxProperty::NumericIntegerLength),
        words::NUMERIC_FRACTION_LENGTH => {
            MatchProperty::Fact(SyntaxProperty::NumericFractionLength)
        }
        words::RANGE_END => MatchProperty::Fact(SyntaxProperty::RangeEnd),
        words::NUMERIC_ORDER => MatchProperty::Fact(SyntaxProperty::NumericOrder),
        words::RANGE_START => MatchProperty::Fact(SyntaxProperty::RangeStart),
        words::NUMERIC_WIDTH => MatchProperty::Fact(SyntaxProperty::NumericWidth),
        words::STATIC_NAME => MatchProperty::Fact(SyntaxProperty::StaticName),
        words::NUMERIC_EXACT => MatchProperty::Fact(SyntaxProperty::NumericExact),
        words::STRING_DECODED => MatchProperty::Fact(SyntaxProperty::StringDecoded),
        words::STRING_RAW => MatchProperty::Fact(SyntaxProperty::StringRaw),
        words::STRING_ESCAPED => MatchProperty::Fact(SyntaxProperty::StringEscaped),
        words::FILE => MatchProperty::File,
        words::BINDING_ID => MatchProperty::Fact(SyntaxProperty::BindingId),
        words::BINDING_KIND => MatchProperty::Fact(SyntaxProperty::BindingKind),
        words::BINDING_STATE => MatchProperty::Fact(SyntaxProperty::BindingState),
        words::BINDING_ACCESS => MatchProperty::Fact(SyntaxProperty::BindingAccess),
        words::BINDING_READS => MatchProperty::Fact(SyntaxProperty::BindingReads),
        words::BINDING_WRITES => MatchProperty::Fact(SyntaxProperty::BindingWrites),
        words::SCOPE_ID => MatchProperty::Fact(SyntaxProperty::ScopeId),
        words::FLOW_REACHABLE => MatchProperty::Fact(SyntaxProperty::FlowReachable),
        words::FLOW_IMPLICIT_RETURN => MatchProperty::Fact(SyntaxProperty::FlowImplicitReturn),
        words::PATTERN_STATUS => MatchProperty::Fact(SyntaxProperty::PatternStatus),
        words::PATTERN_FLAGS => MatchProperty::Fact(SyntaxProperty::PatternFlags),
        words::PATTERN_CHARACTER => MatchProperty::Fact(SyntaxProperty::PatternCharacter),
        words::PATTERN_CLASS => MatchProperty::Fact(SyntaxProperty::PatternClass),
        words::BINDING_DEPTH => MatchProperty::Fact(SyntaxProperty::BindingDepth),
        words::BINDING_VALUE_READS => MatchProperty::Fact(SyntaxProperty::BindingValueReads),
        words::BINDING_DECLARATION => MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
        words::PATTERN_SEQUENCE => MatchProperty::Fact(SyntaxProperty::PatternSequence),
        words::PATTERN_ISSUE => MatchProperty::Fact(SyntaxProperty::PatternIssue),
        words::PATTERN_REFERENCE => MatchProperty::Fact(SyntaxProperty::PatternReference),
        words::BINDING_TARGET => MatchProperty::Fact(SyntaxProperty::BindingTarget),

        words::DECORATION_ITEM => MatchProperty::Fact(SyntaxProperty::DecorationItem),
        words::DECORATION_TARGET => MatchProperty::Fact(SyntaxProperty::DecorationTarget),
        words::DECORATION_ARGUMENTS => MatchProperty::Fact(SyntaxProperty::DecorationArguments),
        _ => return Err(PatternFault::Element),
    })
}

/// Bind each alternative independently to the same lexical definitions.
fn bind_clause(
    rule: &MatchRule,
    clause: &WrittenClause,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<MatchClause, PatternFault> {
    let mut names = vec![clause.emit.clone()];
    let extent = match &clause.extent {
        WrittenExtent::FromLine(other) => MatchExtent::FromLine(slot(&mut names, other)),
        WrittenExtent::ThroughLine(other) => MatchExtent::ThroughLine(slot(&mut names, other)),
        WrittenExtent::Until(other) => MatchExtent::Until(slot(&mut names, other)),
        WrittenExtent::Since(other) => MatchExtent::Since(slot(&mut names, other)),
        WrittenExtent::LineUntil(other) => MatchExtent::LineUntil(slot(&mut names, other)),
        WrittenExtent::First => MatchExtent::First,
        WrittenExtent::Exclude(key) => MatchExtent::Exclude(match key {
            CaptureName::Anonymous => 0_usize.into(),
            CaptureName::Named(key) => slot(&mut names, key),
        }),
        WrittenExtent::Single => MatchExtent::Single,
        WrittenExtent::Span(other) => MatchExtent::Span(slot(&mut names, other)),
        WrittenExtent::Gap(other) => MatchExtent::Gap(slot(&mut names, other)),
        WrittenExtent::Keyed(other) => MatchExtent::Keyed(slot(&mut names, other)),
    };
    let conditions = clause
        .conditions
        .iter()
        .map(|test| condition(test, &mut names))
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen_refs = HashSet::new();
    reserve_edge_key_slots(&clause.root, rule, &mut names, &mut seen_refs);
    let owner = match &clause.suppression {
        WrittenSuppression::Call(call) => match &call.owner {
            CaptureName::Anonymous => PolicyScope::Finding,
            CaptureName::Named(name) => PolicyScope::Binding(slot(&mut names, name)),
        },
        WrittenSuppression::Unconditional | WrittenSuppression::Comments { .. } => {
            PolicyScope::Finding
        }
    };
    let mut scope = Resolution {
        names,
        rule,
        vocabulary,
        node_count,
        bound: HashSet::new(),
        active: HashSet::new(),
    };
    let root = resolve_shape(&mut scope, &clause.root)?;
    if let Some(missing) = scope.names.iter().find(|name| !scope.bound.contains(*name)) {
        return Err(PatternFault::Binding(missing.clone()));
    }
    for guard in &conditions {
        if let MatchValue::Path(query) = &guard.right {
            validate_path(&scope, query)?;
        }
        if matches!(guard.comparison, Comparison::Matches | Comparison::Excludes)
            && !matches!(
                &guard.left,
                MatchValue::Between(_, _)
                    | MatchValue::Read(
                        _,
                        MatchProperty::File
                            | MatchProperty::Fact(
                                SyntaxProperty::StringDecoded
                                    | SyntaxProperty::StaticName
                                    | SyntaxProperty::BindingTarget
                                    | SyntaxProperty::PatternFlags
                                    | SyntaxProperty::PatternCharacter
                                    | SyntaxProperty::DecorationItem
                                    | SyntaxProperty::DecorationTarget
                                    | SyntaxProperty::NumericDigits
                                    | SyntaxProperty::NumericSuffix,
                            ),
                    )
            )
            && !matches!(&guard.left,MatchValue::Read(slot, MatchProperty::Text)
                    if binding_class(&root, *slot) == ControlFlow::Break(MatchElement::Token))
        {
            return Err(PatternFault::Element);
        }
    }
    Ok(MatchClause {
        root,
        extent,
        conditions,
        suppression: match &clause.suppression {
            WrittenSuppression::Unconditional => EmissionPolicy::Unconditional,
            WrittenSuppression::Comments {
                rule: name,
                directive,
                entry,
            } => EmissionPolicy::Comments {
                rule: name.clone(),
                directive: directive.clone(),
                entry: entry.clone(),
            },
            WrittenSuppression::Call(call) => EmissionPolicy::Suppress(PolicyRequest {
                kind: match call.name.as_ref() {
                    words::ATTRIBUTES => SuppressionKind::Attributes,
                    _ => return Err(PatternFault::Suppression(call.name.clone())),
                },
                argument: call.argument.clone(),
                owner,
            }),
        },
    })
}

/// Only lexical bindings expose raw bytes to a regular expression.
fn binding_class(shape: &StructuralMatch, slot: Count) -> ControlFlow<MatchElement> {
    let mode = if slot == Count(0) {
        CaptureMode::Project
    } else {
        CaptureMode::Operand(slot)
    };
    if shape.capture == mode {
        ControlFlow::Break(shape.element)
    } else {
        shape
            .edges
            .iter()
            .try_for_each(|edge| binding_class(&edge.target, slot))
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
        PatternAxis::Parent => Navigation::Parent,
        PatternAxis::Nearest => Navigation::Nearest,
        PatternAxis::After => Navigation::After,
        PatternAxis::Ancestor => Navigation::Ancestor,
        PatternAxis::Before => Navigation::Before,
        PatternAxis::Next => Navigation::Next,
        PatternAxis::Leading => Navigation::Leading,
        PatternAxis::Prior => Navigation::Prior,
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
        PatternPath::Outside(stops) => {
            EdgePath::Outside(resolve_kinds(scope, ElementClass::Node, stops)?)
        }
        PatternPath::Direct => EdgePath::Direct,
        PatternPath::Through(name) => EdgePath::Through(resolve_wrapper(scope, name)?),
    };
    let target = resolve_shape(scope, &edge.target)?;
    let key = resolve_edge_key(scope, navigation, &edge.key, &target)?;
    if matches!(seal, Seal::Absent | Seal::Count(_) | Seal::MoreThan(_))
        && let ControlFlow::Break(index) = first_capture(&target)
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
        key,
        target,
    })
}

/// Pre-allocate slot indices for any `on a.prop = b.prop` edge keys before resolving shapes.
fn reserve_edge_key_slots(
    pattern: &WrittenPattern,
    rule: &MatchRule,
    names: &mut Vec<WordText>,
    visited: &mut HashSet<WordText>,
) {
    if let PatternHead::Reference(name) = &pattern.head
        && visited.insert(name.clone())
        && let Some(def) = rule.patterns.iter().find(|item| item.name == *name)
    {
        reserve_edge_key_slots(&def.body, rule, names, visited);
        let _removed = visited.remove(name);
    }
    for edge in &pattern.edges {
        if let PatternEdgeKey::Equal { left, right, .. } = &edge.key {
            let _left = slot(names, left);
            let _right = slot(names, right);
        }
        reserve_edge_key_slots(&edge.target, rule, names, visited);
    }
}

/// Resolve and validate an `on left.prop = right.prop` sibling edge key.
fn resolve_edge_key(
    scope: &mut Resolution<'_>,
    navigation: Navigation,
    key: &PatternEdgeKey,
    target: &StructuralMatch,
) -> Result<EdgeKey, PatternFault> {
    let PatternEdgeKey::Equal {
        left,
        right,
        property: prop_word,
    } = key
    else {
        return Ok(EdgeKey::Unkeyed);
    };
    if !matches!(navigation, Navigation::After | Navigation::Before) || left == right {
        return Err(PatternFault::Element);
    }
    let prop = property(prop_word)?;
    if is_indexable_key(prop) != LeafKind::Leaf {
        return Err(PatternFault::Element);
    }
    let left_slot = slot(&mut scope.names, left);
    let right_slot = slot(&mut scope.names, right);
    let left_in_target = SlotPresence::inspect(target, left_slot) == SlotPresence::Bound;
    let right_in_target = SlotPresence::inspect(target, right_slot) == SlotPresence::Bound;
    if left_in_target == right_in_target {
        return Err(PatternFault::Element);
    }
    let (sibling, owner) = if left_in_target {
        (left_slot, right_slot)
    } else {
        (right_slot, left_slot)
    };
    Ok(EdgeKey::Equal {
        sibling,
        owner,
        property: prop,
    })
}

/// Identify the first escaping capture inside a reduction.
fn first_capture(shape: &StructuralMatch) -> ControlFlow<Count> {
    match shape.capture {
        CaptureMode::Project => ControlFlow::Break(Count(0)),
        CaptureMode::Operand(index) => ControlFlow::Break(index),
        CaptureMode::Local => shape
            .edges
            .iter()
            .try_for_each(|edge| first_capture(&edge.target)),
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
                ElementClass::Element => 0..scope.vocabulary.kinds.len(),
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
        if class != ElementClass::Element
            && (usize::from(u16::from(kind)) < usize::from(scope.node_count))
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

/// Repeated constraints on a single operator intersect in one dispatch tag.
fn refine_tag(tests: &mut Vec<StructuralTest>, wanted: &[KindBits]) {
    if let Some(StructuralTest::Tag(tags)) = tests
        .iter_mut()
        .find(|constraint| matches!(constraint, StructuralTest::Tag(_)))
    {
        tags.retain(|kind| wanted.contains(kind));
    } else {
        tests.push(StructuralTest::Tag(wanted.to_vec()));
    }
}

/// Resolve a typed structural pattern without creating relational operators.
fn resolve_shape(
    scope: &mut Resolution<'_>,
    tree: &WrittenPattern,
) -> Result<StructuralMatch, PatternFault> {
    let mut shape = expand(scope, tree)?;
    // Refine the complete pattern, including all properties at reference sites.
    if let Some(index) = scope
        .vocabulary
        .fields
        .iter()
        .position(|field| field.as_ref() == words::OP)
    {
        let op = Navigation::Field(
            u16::try_from(index)
                .map_err(|_err| PatternFault::Element)?
                .into(),
        );
        shape.edges.retain(|edge| {
            if edge.navigation != op
                || edge.through != EdgePath::Direct
                || !matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                || edge.target.element != MatchElement::Token
            {
                return true;
            }
            refine_tag(&mut shape.tests, &edge.target.kinds);
            edge.target.capture != CaptureMode::Local
                || !edge.target.tests.is_empty()
                || !edge.target.edges.is_empty()
        });
    }
    if shape
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Tag(tags) if tags.is_empty()))
    {
        return Err(PatternFault::Element);
    }
    Ok(shape)
}

/// Expand references before specializing any operator constraints.
fn expand(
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
            let body = expand(scope, &definition.body)?;
            let _removed = scope.active.remove(name);
            body
        }
        PatternHead::Kinds(words) | PatternHead::Except(words) => {
            let mut kinds = resolve_kinds(scope, tree.class, words)?;
            if matches!(tree.head, PatternHead::Except(_)) {
                let excluded = kinds;
                kinds = resolve_kinds(
                    scope,
                    tree.class,
                    &[WordText::from(words::WILDCARD.to_owned())],
                )?;
                kinds.retain(|kind| !excluded.contains(kind));
            }
            StructuralMatch {
                element: match tree.class {
                    ElementClass::Element => MatchElement::Element,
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
    lower_properties(scope, &tree.properties, &mut shape)?;
    let token = shape
        .kinds
        .iter()
        .all(|kind| usize::from(u16::from(*kind)) >= usize::from(scope.node_count));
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

/// Lower local `NodeProperty` predicates with strict vocabulary and leaf-node regex validation.
fn lower_properties(
    scope: &Resolution<'_>,
    properties: &[NodeProperty],
    shape: &mut StructuralMatch,
) -> Result<(), PatternFault> {
    let token = shape
        .kinds
        .iter()
        .all(|kind| usize::from(u16::from(*kind)) >= usize::from(scope.node_count));
    let leaf_node = shape.element == MatchElement::Node
        && !shape.kinds.is_empty()
        && shape.kinds.iter().all(|&kind| {
            LeafKind::classify(scope.vocabulary, scope.node_count, kind) == LeafKind::Leaf
        });
    for test in properties {
        if shape.element != MatchElement::Token
            && !leaf_node
            && matches!(
                test,
                NodeProperty::Matches(_) | NodeProperty::Excludes(_) | NodeProperty::Capture(_)
            )
        {
            return Err(PatternFault::Element);
        }
        let predicate = match test {
            NodeProperty::Matches(word) => StructuralTest::Matches(word.clone()),
            NodeProperty::Excludes(word) => StructuralTest::Excludes(word.clone()),
            NodeProperty::Capture(word) if shape.capture != CaptureMode::Local => {
                StructuralTest::Capture(word.clone())
            }
            NodeProperty::Source(bytes) | NodeProperty::Text(bytes) => {
                StructuralTest::Source(bytes.clone())
            }
            NodeProperty::SourceIn(words) if !words.is_empty() => {
                StructuralTest::SourceOneOf(words.clone())
            }
            NodeProperty::SourceNotIn(words) if !words.is_empty() => {
                StructuralTest::ExcludeSourceOneOf(words.clone())
            }
            NodeProperty::Op(word) if !token => {
                if let Ok(kind) = resolve_kind(scope, word) {
                    refine_tag(&mut shape.tests, &[kind]);
                } else {
                    let spellings =
                        validate_op_spellings(scope.vocabulary, std::slice::from_ref(word))?;
                    shape.tests.push(StructuralTest::OpSpelling(spellings));
                }
                continue;
            }
            NodeProperty::OpIn(words) if !token => {
                StructuralTest::OpSpelling(validate_op_spellings(scope.vocabulary, words)?)
            }
            NodeProperty::OpNotIn(words) if !token => {
                StructuralTest::ExcludeOpSpelling(validate_op_spellings(scope.vocabulary, words)?)
            }
            NodeProperty::LineHead => StructuralTest::LineHead,
            NodeProperty::StartLine(value) => StructuralTest::Line(count(*value)?),
            NodeProperty::Capture(_)
            | NodeProperty::Op(_)
            | NodeProperty::OpIn(_)
            | NodeProperty::OpNotIn(_)
            | NodeProperty::SourceIn(_)
            | NodeProperty::SourceNotIn(_) => {
                return Err(PatternFault::Element);
            }
        };
        shape.tests.push(predicate);
    }
    Ok(())
}

/// Assign dense slots only to values live at the projection.
fn slot(names: &mut Vec<WordText>, name: &WordText) -> Count {
    if let Some(index) = names.iter().position(|other| other == name) {
        return index.into();
    }
    names.push(name.clone());
    (names.len() - 1).into()
}

/// Bind and type-check a scalar expression.
fn scalar(value: &WrittenValue, names: &mut Vec<WordText>) -> Result<MatchValue, PatternFault> {
    Ok(match value {
        WrittenValue::Path(_) => return Err(PatternFault::Element),
        WrittenValue::Bytes(text) => MatchValue::Bytes(text.clone()),
        WrittenValue::ByteSet(values) => {
            if values.is_empty() {
                return Err(PatternFault::Element);
            }
            MatchValue::ByteSet(values.clone())
        }
        WrittenValue::Number(number) => MatchValue::Number(*number),
        WrittenValue::Property(name, word) => MatchValue::Read(slot(names, name), property(word)?),
        WrittenValue::Add(lhs, rhs) | WrittenValue::Subtract(lhs, rhs) => {
            let left = Box::new(scalar(lhs, names)?);
            let right = Box::new(scalar(rhs, names)?);
            if ScalarDomain::from(left.as_ref()) != ScalarDomain::Number
                || ScalarDomain::from(right.as_ref()) != ScalarDomain::Number
            {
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

            (words::BIT_LENGTH, [source, base]) => {
                let input = scalar(source, names)?;
                let radix = scalar(base, names)?;
                if ScalarDomain::from(&input) != ScalarDomain::Text
                    || ScalarDomain::from(&radix) != ScalarDomain::Number
                {
                    return Err(PatternFault::Element);
                }
                MatchValue::BitLength(Box::new(input), Box::new(radix))
            }
            (words::STRIP_PREFIX | words::STRIP_SUFFIX, [source, WrittenValue::Bytes(prefix)]) => {
                let input = scalar(source, names)?;
                if ScalarDomain::from(&input) != ScalarDomain::Text {
                    return Err(PatternFault::Element);
                }
                if function.as_ref() == words::STRIP_PREFIX {
                    MatchValue::StripPrefix(Box::new(input), prefix.clone())
                } else {
                    MatchValue::StripSuffix(Box::new(input), prefix.clone())
                }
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
    if let (WrittenValue::Property(owner, key), WrittenValue::Path(query)) =
        (&test.left, &test.right)
        && key.as_ref() == words::FLOW_PATH
        && test.operator.as_ref() == words::EQUAL
    {
        return Ok(MatchCondition {
            left: MatchValue::Read(
                slot(names, owner),
                MatchProperty::Fact(SyntaxProperty::FlowPath),
            ),
            comparison: Comparison::Equal,
            right: MatchValue::Path(query.clone()),
        });
    }
    let left = if let WrittenValue::Call(name, args) = &test.left
        && matches!(name.as_ref(), words::MAX | words::COUNT_DISTINCT)
        && let [input] = args.as_slice()
    {
        let column = series(input, names)?;
        if name.as_ref() == words::MAX {
            MatchValue::Maximum(column)
        } else {
            MatchValue::DistinctCount(column)
        }
    } else if let WrittenValue::Call(name, args) = &test.left
        && name.as_ref() == words::SAME_SET
        && let [
            WrittenValue::Property(lhs, first),
            WrittenValue::Property(rhs, last),
        ] = args.as_slice()
        && first.as_ref() == words::TEXT
        && last.as_ref() == words::TEXT
    {
        MatchValue::SameSet(slot(names, lhs), slot(names, rhs))
    } else {
        scalar(&test.left, names)?
    };
    let right = scalar(&test.right, names)?;
    if ScalarDomain::from(&left) != ScalarDomain::from(&right) {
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
        words::IN if matches!(right, MatchValue::ByteSet(_)) => Comparison::In,
        words::NOT_IN if matches!(right, MatchValue::ByteSet(_)) => Comparison::NotIn,
        _ => return Err(PatternFault::Element),
    };
    if ScalarDomain::from(&left) == ScalarDomain::Expression
        && !matches!(comparison, Comparison::Equal | Comparison::Unequal)
    {
        return Err(PatternFault::Element);
    }
    Ok(MatchCondition {
        left,
        comparison,
        right,
    })
}

/// Only numeric provider columns can enter window arithmetic.
fn series(value: &WrittenValue, names: &mut Vec<WordText>) -> Result<Series, PatternFault> {
    if let WrittenValue::Subtract(lhs, rhs) = value {
        return Ok(Series::Difference(
            Box::new(series(lhs, names)?),
            Box::new(series(rhs, names)?),
        ));
    }
    if let WrittenValue::Call(name, args) = value
        && name.as_ref() == words::PRIOR_MAX
        && let [values, keys] = args.as_slice()
    {
        return Ok(Series::PriorMax(
            Box::new(series(values, names)?),
            Box::new(series(keys, names)?),
        ));
    }
    if let WrittenValue::Property(..) = value {
        let column = scalar(value, names)?;
        if let MatchValue::Read(slot, MatchProperty::Start) = column {
            return Ok(Series::Start(slot));
        }
        if ScalarDomain::from(&column) == ScalarDomain::Number
            && let MatchValue::Read(slot, MatchProperty::Fact(field)) = column
        {
            return Ok(Series::Column(slot, field));
        }
    }
    Err(PatternFault::Element)
}
/// Check all steps and operator restrictions against the provider vocabulary.
fn validate_path(scope: &Resolution<'_>, query: &PathQuery) -> Result<(), PatternFault> {
    let node = |name: &WordText| {
        let kind = resolve_kind(scope, name)?;
        if usize::from(u16::from(kind)) >= usize::from(scope.node_count) {
            return Err(PatternFault::Element);
        }
        Ok(())
    };
    let operator = |name: &WordText| {
        if scope
            .vocabulary
            .fixed
            .iter()
            .any(|word| word.as_ref() == name.as_ref())
        {
            Ok(())
        } else {
            Err(PatternFault::Element)
        }
    };
    match query {
        PathQuery::Void => {}
        PathQuery::Before(targets, parent, child) => {
            targets.iter().chain([parent, child]).try_for_each(node)?;
        }
        PathQuery::Count(_, selectors) => {
            for path in selectors {
                path.kinds.iter().try_for_each(node)?;
                path.operators.values().try_for_each(operator)?;
            }
        }
    }
    Ok(())
}
