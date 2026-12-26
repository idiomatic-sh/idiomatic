//! Bind structural patterns to a single provider's closed vocabulary.
use super::concepts::conditions::schema::{
    AssignedSlot, BoundCondition, BoundOrGroups, ConditionEnv,
};
use super::concepts::expand::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern, ExpandedShapes,
    MAX_EXPANDED_BRANCHES, SelfAliasMap,
};
use super::concepts::properties::schema::{AppliedProperties, PropertyEnv};
use super::constants as words;
use super::interface::PatternPlanServicePort;
use super::schema::{
    BoundProperty, BoundSlots, BoundSuppression, CheckedOrGroup, CheckedPathQuery,
    CheckedRegexGuard, DescendantScans, EnclosingSeal, InferredEdgeKey, KeyIndexability,
};
use super::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchClause, MatchCondition, MatchElement,
    MatchExtent, MatchPlan, MatchValue, Navigation, PatternFault, PlanProfile, PolicyScope, Seal,
    SpanBound, StructuralEdge, StructuralMatch, StructuralTest, Wrapper, WrapperBranch,
    WrapperField as PlanWrapperField,
};
use instrumentation::Instruments;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    CaptureName, ConstValue, EdgeKeySpec, ElementClass, MatchRule, NodeProperty, PatternPath,
    Quantifier, WrittenClause, WrittenExtent, WrittenSpatialFilter, WrittenSuppression,
    WrittenWrapperField,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use std::collections::{BTreeMap, HashSet};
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

/// Resolution state for one concrete expanded clause.
struct Resolution<'a> {
    /// Original parsed definitions.
    rule: &'a MatchRule,
    /// Provider supplying all numeric coordinates.
    vocabulary: &'a KindVocabulary,
    /// Beginning of the token range.
    node_count: Count,
    /// Captures read by the terminal or correlated inline joins.
    names: Vec<WordText>,
    /// Self-match alias map (`alias -> canonical`).
    aliases: &'a BTreeMap<WordText, WordText>,
    /// Captured variables.
    bound: HashSet<WordText>,
    /// Enclosing and earlier positive sibling captures currently visible to nested inline joins.
    visible: HashSet<WordText>,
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
        self.instruments.measure(module_path!().into(), || {
            let rule = self.parser.parse(source).map_err(PatternFault::Syntax)?;
            let mut declarations = HashSet::new();
            for name in rule
                .patterns
                .iter()
                .map(|def| &def.name)
                .chain(rule.steps.iter().map(|def| &def.name))
                .chain(rule.consts.iter().map(|def| &def.name))
            {
                if !declarations.insert(name) {
                    return Err(PatternFault::Duplicate(name.clone()));
                }
            }
            for constant in &rule.consts {
                let valid = match &constant.value {
                    ConstValue::Words(words) => !words.is_empty(),
                    ConstValue::Tuples(rows) => {
                        rows.first().is_some_and(|first| {
                            first.len() >= 2 && rows.iter().all(|row| row.len() == first.len())
                        })
                    }
                };
                if !valid {
                    return Err(PatternFault::Element);
                }
            }
            let mut clauses = Vec::new();
            for written in std::iter::once(&rule.first).chain(&rule.alternatives) {
                let lowered = bind_clause(&rule, written, vocabulary, node_count)?;
                if clauses.len() + lowered.len() > MAX_EXPANDED_BRANCHES {
                    return Err(PatternFault::Range);
                }
                clauses.extend(lowered);
            }
            let mut iter = clauses.into_iter();
            let first = iter.next().ok_or(PatternFault::Element)?;
            let alternatives = iter.collect();
            let plan = MatchPlan {
                first,
                alternatives,
            };
            for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
                let DescendantScans { .. } = DescendantScans::try_from((&clause.root, vocabulary))?;
            }
            Ok(plan)
        })
    }

    fn explain(&self, plan: &MatchPlan) -> PlanProfile {
        self.instruments
            .measure(module_path!().into(), || PlanProfile::from(plan))
    }
}

/// Expand disjunctive patterns/`contains_self` and bind every resulting concrete clause.
fn bind_clause(
    rule: &MatchRule,
    clause: &WrittenClause,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<Vec<MatchClause>, PatternFault> {
    let mut active = HashSet::new();
    let ExpandedShapes(expanded_roots) =
        ExpandedShapes::try_from((&clause.root, rule, vocabulary, node_count, &mut active))?;
    let mut bound_clauses = Vec::with_capacity(expanded_roots.len());
    for expanded_root in &expanded_roots {
        bound_clauses.push(bind_expanded_clause(
            rule,
            clause,
            expanded_root,
            vocabulary,
            node_count,
        )?);
    }
    Ok(bound_clauses)
}

/// Lower a written clause extent into indexed capture slots.
fn resolve_extent(
    extent: &WrittenExtent,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) -> MatchExtent {
    let mut slot = |other: &WordText| AssignedSlot::from((&mut *names, aliases, other)).0;
    let (s0, e0) = (SpanBound::Start(Count(0)), SpanBound::End(Count(0)));
    match extent {
        WrittenExtent::ThroughLine(other) => MatchExtent::Bounds(s0, SpanBound::NextLine(slot(other))),
        WrittenExtent::Until(other) => MatchExtent::Bounds(s0, SpanBound::Start(slot(other))),
        WrittenExtent::Since(other) => MatchExtent::Bounds(e0, SpanBound::End(slot(other))),
        WrittenExtent::LineUntil(other) => {
            MatchExtent::Bounds(SpanBound::LineStart(Count(0)), SpanBound::Start(slot(other)))
        }
        WrittenExtent::Gap(other) => MatchExtent::Bounds(e0, SpanBound::Start(slot(other))),
        WrittenExtent::First => MatchExtent::First,
        WrittenExtent::Exclude(CaptureName::Anonymous) => MatchExtent::Exclude(0_usize.into()),
        WrittenExtent::Exclude(CaptureName::Named(key)) => MatchExtent::Exclude(slot(key)),
        WrittenExtent::ExcludeSpan(other) => MatchExtent::ExcludeSpan(slot(other)),
        WrittenExtent::Single => MatchExtent::Single,
        WrittenExtent::Line => MatchExtent::Line,
        WrittenExtent::Span(other) => MatchExtent::Span(slot(other)),
        WrittenExtent::Keyed(other) => MatchExtent::Keyed(slot(other)),
    }
}

/// Pre-allocate dense capture slots for outer/sibling bindings referenced by inline joins.
fn collect_join_slots(
    tree: &ExpandedPattern,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) {
    for prop in &tree.properties {
        if let NodeProperty::Join { other, .. } = prop {
            let AssignedSlot(_) = AssignedSlot::from((&mut *names, aliases, other));
        }
    }
    for edge in &tree.edges {
        collect_join_slots(&edge.target, names, aliases);
    }
}

/// Bind one concrete non-disjunctive clause to dense capture slots and provider coordinates.
fn bind_expanded_clause(
    rule: &MatchRule,
    clause: &WrittenClause,
    expanded_root: &ExpandedPattern,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<MatchClause, PatternFault> {
    let SelfAliasMap(aliases) = SelfAliasMap::from(expanded_root);
    let primary_emit = aliases.get(&clause.emit).unwrap_or(&clause.emit).clone();
    let mut names = vec![primary_emit];
    let extent = resolve_extent(&clause.extent, &mut names, &aliases);
    let mut cond_env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: rule.consts.as_slice(),
        vocabulary,
        node_count,
    };
    let conditions = clause
        .conditions
        .iter()
        .map(|test| BoundCondition::try_from((test, &mut cond_env)).map(|bound| bound.0))
        .collect::<Result<Vec<_>, _>>()?;
    let BoundOrGroups(or_groups) =
        BoundOrGroups::try_from((clause.or_groups.as_slice(), &mut cond_env))?;
    let owner = match &clause.suppression {
        WrittenSuppression::Call(call) => match &call.owner {
            CaptureName::Anonymous => PolicyScope::Finding,
            CaptureName::Named(name) => {
                PolicyScope::Binding(AssignedSlot::from((&mut names, &aliases, name)).0)
            }
        },
        WrittenSuppression::Unconditional
        | WrittenSuppression::Comments { .. }
        | WrittenSuppression::AuditComments { .. } => PolicyScope::Finding,
    };
    collect_join_slots(expanded_root, &mut names, &aliases);
    let mut scope = Resolution {
        names,
        aliases: &aliases,
        rule,
        vocabulary,
        node_count,
        bound: HashSet::new(),
        visible: HashSet::new(),
    };
    let mut root = resolve_shape(&mut scope, expanded_root)?;
    if matches!(root.element, MatchElement::Node | MatchElement::Element) && root.kinds.is_empty() {
        return Err(PatternFault::Element);
    }
    if let Some(missing) = scope.names.iter().find(|name| !scope.bound.contains(*name)) {
        return Err(PatternFault::Binding(missing.clone()));
    }
    infer_edge_keys(
        &mut root,
        &conditions,
        &HashSet::new(),
        EnclosingSeal::ExistsOnly,
    );
    for group in &or_groups {
        let CheckedOrGroup = CheckedOrGroup::try_from(group)?;
    }
    let all_guards = conditions.iter().chain(
        or_groups
            .iter()
            .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
    );
    for guard in all_guards {
        if let MatchValue::Path(query) = &guard.right {
            let CheckedPathQuery =
                CheckedPathQuery::try_from((query, scope.vocabulary, scope.node_count))?;
        }
        let CheckedRegexGuard = CheckedRegexGuard::try_from((&root, guard))?;
    }
    let BoundSuppression(suppression) = BoundSuppression::try_from((&clause.suppression, owner))?;
    Ok(MatchClause {
        root,
        extent,
        conditions,
        or_groups,
        suppression,
    })
}

/// Reject negative values and architecture-dependent overflow.
fn count(value: Integer) -> Result<Count, PatternFault> {
    match usize::try_from(i64::from(value)) {
        Ok(parsed) => Ok(Count::from(parsed)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve exact spelling without interning.
fn resolve_kind(scope: &Resolution<'_>, word: &WordText) -> Result<KindBits, PatternFault> {
    let index = scope
        .vocabulary
        .kinds
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Kind(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(KindBits::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve a kind that must belong to the grammar `Node` partition.
fn resolve_node_kind(scope: &Resolution<'_>, word: &WordText) -> Result<KindBits, PatternFault> {
    let kind = resolve_kind(scope, word)?;
    if usize::from(u16::from(kind)) >= usize::from(scope.node_count) {
        return Err(PatternFault::Element);
    }
    Ok(kind)
}

/// Resolve only edge-role spellings.
fn resolve_field(scope: &Resolution<'_>, word: &WordText) -> Result<FieldCode, PatternFault> {
    let index = scope
        .vocabulary
        .fields
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Field(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(FieldCode::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve an independently reusable wrapper step (single, multi-branch, unfielded, or predicated).
fn resolve_wrapper(scope: &Resolution<'_>, name: &WordText) -> Result<EdgePath, PatternFault> {
    let step = scope
        .rule
        .steps
        .iter()
        .find(|def| def.name == *name)
        .ok_or_else(|| PatternFault::Definition(name.clone()))?;
    if step.alternatives.is_empty()
        && step.first_branch.properties.is_empty()
        && let WrittenWrapperField::Named(field) = &step.first_branch.field
    {
        return Ok(EdgePath::Through(Wrapper {
            kind: resolve_node_kind(scope, &step.first_branch.kind)?,
            field: resolve_field(scope, field)?,
        }));
    }
    let empty_aliases = BTreeMap::new();
    let empty_visible = HashSet::new();
    let prop_env = PropertyEnv {
        vocabulary: scope.vocabulary,
        node_count: scope.node_count,
        consts: scope.rule.consts.as_slice(),
        names: &[],
        aliases: &empty_aliases,
        visible: &empty_visible,
    };
    let mut branches = Vec::with_capacity(1 + step.alternatives.len());
    for branch in std::iter::once(&step.first_branch).chain(&step.alternatives) {
        let kind = resolve_node_kind(scope, &branch.kind)?;
        let field = match &branch.field {
            WrittenWrapperField::Named(word) => PlanWrapperField::Field(resolve_field(scope, word)?),
            WrittenWrapperField::Any => PlanWrapperField::Any,
        };
        let mut guard_shape = StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![kind],
            line_spatial: LineSpatialFilter::Any,
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Local,
        };
        let AppliedProperties =
            AppliedProperties::try_from((&prop_env, branch.properties.as_slice(), &mut guard_shape))?;
        branches.push(WrapperBranch {
            kind,
            field,
            tests: guard_shape.tests,
        });
    }
    Ok(EdgePath::ThroughAny(branches))
}

/// Allocate an internal operand slot when an anonymous node participates in an explicit `by <prop>` key.
fn ensure_key_slot(scope: &mut Resolution<'_>, capture: &mut CaptureMode) -> Count {
    match *capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) => index,
        CaptureMode::Local => {
            let index = Count::from(scope.names.len());
            let synthetic = WordText::from(format!("__key_slot_{}", usize::from(index)));
            scope.names.push(synthetic.clone());
            scope.bound.extend([synthetic]);
            *capture = CaptureMode::Operand(index);
            index
        }
    }
}

/// Seal the subquery in its parent's scope.
fn resolve_edge(
    scope: &mut Resolution<'_>,
    parent_element: MatchElement,
    parent_capture: &mut CaptureMode,
    edge: &ExpandedEdge,
) -> Result<StructuralEdge, PatternFault> {
    let navigation = match &edge.axis {
        ExpandedAxis::Field(name) => Navigation::Field(resolve_field(scope, name)?),
        ExpandedAxis::Has => Navigation::Child,
        ExpandedAxis::Contains => Navigation::Descendant,
        ExpandedAxis::Parent => Navigation::Parent,
        ExpandedAxis::Nearest => Navigation::Nearest,
        ExpandedAxis::After => Navigation::After,
        ExpandedAxis::Ancestor => Navigation::Ancestor,
        ExpandedAxis::Before => Navigation::Before,
        ExpandedAxis::Next => Navigation::Next,
        ExpandedAxis::Leading => Navigation::Leading,
        ExpandedAxis::Prior => Navigation::Prior,
        ExpandedAxis::Prev => Navigation::Prev,
        ExpandedAxis::Declaration => Navigation::Declaration,
        ExpandedAxis::Shadowed => Navigation::Shadowed,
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
        PatternPath::Through(name) => resolve_wrapper(scope, name)?,
    };
    let mut target = resolve_shape(scope, &edge.target)?;
    if target.element == MatchElement::File
        || (parent_element == MatchElement::Line
            && (target.element != MatchElement::Line
                || !matches!(navigation, Navigation::Prev | Navigation::Next)
                || !matches!(through, EdgePath::Direct)
                || target.line_spatial != LineSpatialFilter::Any))
        || (parent_element != MatchElement::Line && target.element == MatchElement::Line)
    {
        return Err(PatternFault::Element);
    }
    if matches!(navigation, Navigation::Declaration | Navigation::Shadowed)
        && (target.element != MatchElement::Node || !matches!(through, EdgePath::Direct))
    {
        return Err(PatternFault::Element);
    }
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
    let key = match &edge.key {
        EdgeKeySpec::Unkeyed => EdgeKey::Unkeyed,
        EdgeKeySpec::By(prop_word) => {
            if !matches!(navigation, Navigation::After | Navigation::Before) {
                return Err(PatternFault::Element);
            }
            let BoundProperty(property) = BoundProperty::try_from(prop_word)?;
            if KeyIndexability::from(property) != KeyIndexability::Indexable {
                return Err(PatternFault::Element);
            }
            let owner = ensure_key_slot(scope, parent_capture);
            let sibling = ensure_key_slot(scope, &mut target.capture);
            EdgeKey::Equal {
                sibling,
                owner,
                property,
            }
        }
    };
    Ok(StructuralEdge {
        navigation,
        through,
        seal,
        key,
        target,
    })
}

/// Infer `EdgeKey::Equal` strictly acyclically on existential `After`/`Before` edges from `where` equalities.
fn infer_edge_keys(
    shape: &mut StructuralMatch,
    conditions: &[MatchCondition],
    outer_owners: &HashSet<Count>,
    enclosing: EnclosingSeal,
) {
    let mut available = outer_owners.clone();
    match shape.capture {
        CaptureMode::Project => drop(available.insert(Count(0))),
        CaptureMode::Operand(index) => drop(available.insert(index)),
        CaptureMode::Local => {}
    }
    let next = |seal: Seal| match (enclosing, seal) {
        (EnclosingSeal::ExistsOnly, Seal::Exists) => EnclosingSeal::ExistsOnly,
        _ => EnclosingSeal::Bounded,
    };
    let mut sibling_field_slots: Vec<(Navigation, HashSet<Count>)> = Vec::new();
    for edge in &mut shape.edges {
        if !matches!(edge.navigation, Navigation::After | Navigation::Before) {
            if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                && edge.key == EdgeKey::Unkeyed
                && enclosing == EnclosingSeal::ExistsOnly
                && let Some((_, prior_slots)) = sibling_field_slots
                    .iter()
                    .find(|(nav, _)| *nav == edge.navigation)
            {
                edge.key = InferredEdgeKey::from((&*edge, conditions, prior_slots)).0;
            }
            infer_edge_keys(&mut edge.target, conditions, &available, next(edge.seal));
            if edge.seal != Seal::Absent {
                let bound = BoundSlots::from(&edge.target).0;
                if matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
                    && edge.seal == Seal::Exists
                {
                    if let Some((_, entry)) = sibling_field_slots
                        .iter_mut()
                        .find(|(nav, _)| *nav == edge.navigation)
                    {
                        entry.extend(bound.iter().copied());
                    } else {
                        sibling_field_slots
                            .push((edge.navigation, bound.iter().copied().collect()));
                    }
                }
                available.extend(bound);
            }
        }
    }
    for edge in &mut shape.edges {
        if matches!(edge.navigation, Navigation::After | Navigation::Before) {
            if edge.key == EdgeKey::Unkeyed && enclosing == EnclosingSeal::ExistsOnly {
                edge.key = InferredEdgeKey::from((&*edge, conditions, &available)).0;
            }
            infer_edge_keys(&mut edge.target, conditions, &available, next(edge.seal));
        }
    }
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
                ElementClass::File | ElementClass::Line => return Err(PatternFault::Element),
            };
            for index in range {
                let Ok(code) = u16::try_from(index) else {
                    return Err(PatternFault::Range);
                };
                kinds.push(KindBits::from(code));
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

/// Resolve a concrete expanded pattern and specialize operator tags.
fn resolve_shape(
    scope: &mut Resolution<'_>,
    tree: &ExpandedPattern,
) -> Result<StructuralMatch, PatternFault> {
    let mut shape = lower_expanded(scope, tree)?;
    if let Some(index) = scope
        .vocabulary
        .fields
        .iter()
        .position(|field| field.as_ref() == words::OP)
    {
        let Ok(code) = u16::try_from(index) else {
            return Err(PatternFault::Element);
        };
        let op = Navigation::Field(code.into());
        shape.edges.retain(|edge| {
            if edge.navigation != op
                || edge.through != EdgePath::Direct
                || !matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                || edge.target.element != MatchElement::Token
            {
                return true;
            }
            if !edge.target.kinds.is_empty() {
                refine_tag(&mut shape.tests, &edge.target.kinds);
            }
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

/// Resolve optional spatial `outside(...)` / `inside(...)` containment filter on a `line` shape.
fn resolve_line_spatial(
    scope: &Resolution<'_>,
    class: ElementClass,
    spatial: &WrittenSpatialFilter,
) -> Result<LineSpatialFilter, PatternFault> {
    match spatial {
        WrittenSpatialFilter::Any => Ok(LineSpatialFilter::Any),
        WrittenSpatialFilter::Outside(words) | WrittenSpatialFilter::Inside(words) => {
            if class != ElementClass::Line || words.is_empty() {
                return Err(PatternFault::Element);
            }
            let mut resolved = words
                .iter()
                .map(|word| resolve_node_kind(scope, word))
                .collect::<Result<Vec<_>, _>>()?;
            resolved.sort_unstable();
            resolved.dedup();
            Ok(if matches!(spatial, WrittenSpatialFilter::Outside(_)) {
                LineSpatialFilter::Outside(resolved)
            } else {
                LineSpatialFilter::Inside(resolved)
            })
        }
    }
}

/// Resolve an `ExpandedHead` into sorted vocabulary kind codes (empty for wildcard).
fn resolve_expanded_kinds(
    scope: &Resolution<'_>,
    class: ElementClass,
    head: &ExpandedHead,
) -> Result<Vec<KindBits>, PatternFault> {
    match head {
        ExpandedHead::Resolved(codes) => Ok(codes.clone()),
        ExpandedHead::Kinds(words) => {
            let mut resolved = resolve_kinds(scope, class, words)?;
            if words.iter().any(|word| word.as_ref() == words::WILDCARD) {
                resolved.clear();
            }
            Ok(resolved)
        }
        ExpandedHead::Except(words) => {
            let excluded = resolve_kinds(scope, class, words)?;
            let mut all =
                resolve_kinds(scope, class, &[WordText::from(words::WILDCARD.to_owned())])?;
            all.retain(|kind| !excluded.contains(kind));
            Ok(all)
        }
    }
}

/// Lower one concrete expanded node into a `StructuralMatch`.
fn lower_expanded(
    scope: &mut Resolution<'_>,
    tree: &ExpandedPattern,
) -> Result<StructuralMatch, PatternFault> {
    let kinds = resolve_expanded_kinds(scope, tree.class, &tree.head)?;
    let line_spatial = resolve_line_spatial(scope, tree.class, &tree.spatial)?;
    let mut shape = StructuralMatch {
        element: match tree.class {
            ElementClass::Element => MatchElement::Element,
            ElementClass::Node => MatchElement::Node,
            ElementClass::Token => MatchElement::Token,
            ElementClass::File => MatchElement::File,
            ElementClass::Line => MatchElement::Line,
        },
        kinds,
        line_spatial,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Local,
    };
    for name in &tree.binds {
        if !scope.bound.insert(name.clone()) {
            return Err(PatternFault::Duplicate(name.clone()));
        }
        if let Some(index) = scope.names.iter().position(|other| other == name) {
            if shape.capture != CaptureMode::Local {
                return Err(PatternFault::Duplicate(name.clone()));
            }
            shape.capture = if index == 0 { CaptureMode::Project } else { CaptureMode::Operand(index.into()) };
        }
    }
    for alias in &tree.self_aliases {
        if !scope.bound.insert(alias.clone()) {
            return Err(PatternFault::Duplicate(alias.clone()));
        }
    }
    let prop_env = PropertyEnv {
        vocabulary: scope.vocabulary,
        node_count: scope.node_count,
        consts: scope.rule.consts.as_slice(),
        names: scope.names.as_slice(),
        aliases: scope.aliases,
        visible: &scope.visible,
    };
    let AppliedProperties =
        AppliedProperties::try_from((&prop_env, tree.properties.as_slice(), &mut shape))?;
    scope.visible.extend(tree.binds.iter().chain(&tree.self_aliases).cloned());
    let token = matches!(shape.element, MatchElement::Token | MatchElement::Line);
    for edge in &tree.edges {
        if shape.element == MatchElement::Line
            && !matches!(edge.axis, ExpandedAxis::Prev | ExpandedAxis::Next)
        {
            return Err(PatternFault::Element);
        }
        if token
            && matches!(
                edge.axis,
                ExpandedAxis::Field(_) | ExpandedAxis::Has | ExpandedAxis::Contains
            )
        {
            return Err(PatternFault::Element);
        }
        let scoped = matches!(
            edge.seal,
            Quantifier::Absent | Quantifier::Count(_) | Quantifier::MoreThan(_)
        );
        let saved_visible = if scoped {
            scope.visible.clone()
        } else {
            HashSet::new()
        };
        shape
            .edges
            .push(resolve_edge(scope, shape.element, &mut shape.capture, edge)?);
        if scoped {
            scope.visible = saved_visible;
        }
    }
    Ok(shape)
}
