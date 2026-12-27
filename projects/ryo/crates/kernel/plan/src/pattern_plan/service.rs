//! Bind structural patterns to a single provider's closed vocabulary.
mod keys;
mod resolve;

use self::resolve::{
    collect_join_slots, count, ensure_key_slot, first_capture, refine_tag, resolve_expanded_kinds,
    resolve_extent, resolve_field, resolve_kinds, resolve_line_spatial, resolve_wrapper,
};
use super::concepts::conditions::schema::{
    AssignedSlot, BoundCondition, BoundOrGroups, ConditionEnv,
};
use super::concepts::expand::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedPattern, ExpandedShapes, MAX_EXPANDED_BRANCHES,
    SelfAliasMap,
};
use super::concepts::properties::schema::{AppliedProperties, PropertyEnv};
use super::constants as words;
use super::interface::PatternPlanServicePort;
use super::schema::{
    BoundProperty, BoundSuppression, CheckedOrGroup, CheckedRegexGuard, DescendantScans,
    EnclosingSeal, KeyIndexability,
};
use super::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchClause, MatchElement, MatchPlan,
    Navigation, PatternFault, PlanProfile, PolicyScope, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{
    KindVocabulary, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    SyntaxPropertyMask,
};
use ryo_ryoql::pattern::interface::PatternServicePort;
use ryo_ryoql::pattern::types::{
    CaptureName, ConstDefinition, ConstValue, EdgeKeySpec, ElementClass, MatchRule,
    PatternDefinition, PatternPath, Quantifier, StepDefinition, WrittenClause, WrittenSuppression,
};
use ryo_ryoql::query_tokens::types::{QueryView, WordText};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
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

/// Borrowed shared `pattern`, `step`, and `const` declarations for rule and clause lowering.
#[derive(Clone, Copy)]
pub(crate) struct RuleDefs<'a> {
    /// Declared `@pattern` macros.
    pub(crate) patterns: &'a [PatternDefinition],
    /// Declared `through` wrapper steps.
    pub(crate) steps: &'a [StepDefinition],
    /// Declared `const` word and tuple sets.
    pub(crate) consts: &'a [ConstDefinition],
}

/// Resolution state for one concrete expanded clause.
struct Resolution<'a> {
    /// Original parsed shared declarations.
    defs: RuleDefs<'a>,
    /// Provider supplying all numeric coordinates.
    vocabulary: &'a KindVocabulary,
    /// Beginning of the token range.
    node_count: Count,
    /// Captures read by the terminal or correlated inline joins.
    names: Vec<WordText>,
    /// Pre-indexed slot lookup for user-declared capture names in `names`.
    name_index: FxHashMap<WordText, usize>,
    /// Self-match alias map (`alias -> canonical`).
    aliases: &'a BTreeMap<WordText, WordText>,
    /// Captured variables borrowed from the expanded clause tree.
    bound: FxHashSet<&'a WordText>,
    /// Enclosing and earlier positive sibling captures currently visible to nested inline joins.
    visible: FxHashSet<WordText>,
    /// Undo log of names inserted into `visible` for zero-clone scoped rollback.
    visible_undo: Vec<&'a WordText>,
}

impl<P, I> PatternPlanServicePort for PatternPlanService<P, I>
where
    P: PatternServicePort,
    I: Instruments,
{
    fn lower_with_capabilities(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, PatternFault> {
        self.instruments.measure(module_path!().into(), || {
            let rule = self.parser.parse(source).map_err(PatternFault::Syntax)?;
            lower_parsed_rule_with_capabilities(&rule, vocabulary, node_count, capabilities)
        })
    }

    fn lower(
        &self,
        source: QueryView<'_>,
        vocabulary: &KindVocabulary,
        node_count: Count,
    ) -> Result<MatchPlan, PatternFault> {
        self.lower_with_capabilities(
            source,
            vocabulary,
            node_count,
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
        )
    }

    fn explain(&self, plan: &MatchPlan) -> PlanProfile {
        self.instruments
            .measure(module_path!().into(), || PlanProfile::from(plan))
    }
}

/// Validate one `const` definition's shape and absence of unresolved params.
fn validate_const(constant: &ConstDefinition) -> Result<(), PatternFault> {
    let valid = match &constant.value {
        ConstValue::Words(words) => !words.is_empty(),
        ConstValue::Tuples(rows) => rows.first().is_some_and(|first| {
            first.len() >= 2 && rows.iter().all(|row| row.len() == first.len())
        }),
        ConstValue::Param(name) => return Err(PatternFault::Definition(name.clone())),
    };
    if !valid {
        return Err(PatternFault::Element);
    }
    Ok(())
}

/// Lower an already-parsed `MatchRule` into a vocabulary-bound `MatchPlan` validated against `capabilities`.
pub(crate) fn lower_parsed_rule_with_capabilities(
    rule: &MatchRule,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let defs = RuleDefs {
        patterns: rule.patterns.as_slice(),
        steps: rule.steps.as_slice(),
        consts: rule.consts.as_slice(),
    };
    lower_clauses_with_capabilities(
        defs,
        &rule.first,
        rule.alternatives.as_slice(),
        vocabulary,
        node_count,
        capabilities,
    )
}

/// Lower borrowed rule declarations and clauses into a vocabulary-bound `MatchPlan`.
pub(crate) fn lower_clauses_with_capabilities(
    defs: RuleDefs<'_>,
    first: &WrittenClause,
    alternatives: &[WrittenClause],
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let mut declarations = FxHashSet::default();
    let mut duplicate = ControlFlow::Continue(());
    for name in defs
        .patterns
        .iter()
        .map(|def| &def.name)
        .chain(defs.steps.iter().map(|def| &def.name))
        .chain(defs.consts.iter().map(|def| &def.name))
    {
        if !declarations.insert(name) {
            duplicate = ControlFlow::Break(name);
            break;
        }
    }
    if let ControlFlow::Break(name) = duplicate {
        return Err(PatternFault::Duplicate(name.clone()));
    }
    for constant in defs.consts {
        validate_const(constant)?;
    }
    let mut clauses = Vec::new();
    for written in std::iter::once(first).chain(alternatives) {
        let lowered = bind_clause(
            defs,
            written,
            vocabulary,
            node_count,
            capabilities.multi_valued_fields,
        )?;
        if clauses.len() + lowered.len() > MAX_EXPANDED_BRANCHES {
            return Err(PatternFault::Range);
        }
        clauses.extend(lowered);
    }
    let mut iter = clauses.into_iter();
    let first_clause = iter.next().ok_or(PatternFault::Element)?;
    let plan = MatchPlan {
        first: first_clause,
        alternatives: iter.collect(),
    };
    for clause in std::iter::once(&plan.first).chain(&plan.alternatives) {
        let DescendantScans { .. } = DescendantScans::try_from((
            &clause.root,
            vocabulary,
            capabilities.multi_valued_fields,
        ))?;
    }
    Ok(plan)
}

/// Expand disjunctive patterns/`contains_self` and bind every resulting concrete clause.
fn bind_clause(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<MatchClause>, PatternFault> {
    let bound = bind_clause_with_slots_and_fields(
        defs,
        clause,
        &[],
        vocabulary,
        node_count,
        multi_valued_fields,
    )?;
    Ok(bound.into_iter().map(|(item, _, _)| item).collect())
}

/// Bound structural clause together with its dense capture slot table and self-alias map.
pub(crate) type BoundClauseSlots = (MatchClause, Vec<WordText>, BTreeMap<WordText, WordText>);

/// Expand disjunctive patterns/`contains_self`, allocating optional extra slots before resolving.
pub(crate) fn bind_clause_with_slots(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<Vec<BoundClauseSlots>, PatternFault> {
    bind_clause_with_slots_and_fields(
        defs,
        clause,
        extra_slots,
        vocabulary,
        node_count,
        MultiValuedFields::EMPTY,
    )
}

/// Expand disjunctive patterns/`contains_self` with explicit field-multiplicity metadata.
fn bind_clause_with_slots_and_fields(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<BoundClauseSlots>, PatternFault> {
    let mut active = FxHashSet::default();
    let ExpandedShapes(expanded_roots) = ExpandedShapes::try_from((
        &clause.root,
        defs.patterns,
        vocabulary,
        node_count,
        &mut active,
    ))?;
    let mut bound_clauses = Vec::with_capacity(expanded_roots.len());
    for expanded_root in &expanded_roots {
        bound_clauses.push(bind_expanded_clause(
            defs,
            clause,
            extra_slots,
            expanded_root,
            vocabulary,
            node_count,
            multi_valued_fields,
        )?);
    }
    Ok(bound_clauses)
}

/// Bind one concrete non-disjunctive clause to dense capture slots and provider coordinates.
fn bind_expanded_clause(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    expanded_root: &ExpandedPattern,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<BoundClauseSlots, PatternFault> {
    let SelfAliasMap(aliases) = SelfAliasMap::from(expanded_root);
    let primary_emit = aliases.get(&clause.emit).unwrap_or(&clause.emit).clone();
    let mut names = vec![primary_emit];
    for extra in extra_slots {
        let AssignedSlot(_) = AssignedSlot::from((&mut names, &aliases, extra));
    }
    let extent = resolve_extent(&clause.extent, &mut names, &aliases);
    let mut cond_env = ConditionEnv {
        names: &mut names,
        aliases: &aliases,
        consts: defs.consts,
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
    let initial_name_count = names.len();
    let name_index: FxHashMap<WordText, usize> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), index))
        .collect();
    let mut scope = Resolution {
        names,
        name_index,
        aliases: &aliases,
        defs,
        vocabulary,
        node_count,
        bound: FxHashSet::default(),
        visible: FxHashSet::default(),
        visible_undo: Vec::new(),
    };
    let mut root = resolve_shape(&mut scope, expanded_root)?;
    if matches!(root.element, MatchElement::Node | MatchElement::Element) && root.kinds.is_empty() {
        return Err(PatternFault::Element);
    }
    if let Some(missing) = scope
        .names
        .iter()
        .take(initial_name_count)
        .find(|name| !scope.bound.contains(*name))
    {
        return Err(PatternFault::Binding(missing.clone()));
    }
    keys::infer_edge_keys(
        &mut root,
        &conditions,
        EnclosingSeal::ExistsOnly,
        multi_valued_fields,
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
        let CheckedRegexGuard = CheckedRegexGuard::try_from((&root, guard))?;
    }
    let BoundSuppression(suppression) = BoundSuppression::try_from((&clause.suppression, owner))?;
    Ok((
        MatchClause {
            root,
            extent,
            conditions,
            or_groups,
            suppression,
        },
        scope.names,
        aliases,
    ))
}

/// Seal the subquery in its parent's scope.
fn resolve_edge<'a>(
    scope: &mut Resolution<'a>,
    parent: &mut StructuralMatch,
    edge: &'a ExpandedEdge,
) -> Result<StructuralEdge, PatternFault> {
    let parent_element = parent.element;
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
            let owner = ensure_key_slot(scope, parent);
            let sibling = ensure_key_slot(scope, &mut target);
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

/// Resolve a concrete expanded pattern and specialize operator tags.
fn resolve_shape<'a>(
    scope: &mut Resolution<'a>,
    tree: &'a ExpandedPattern,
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
                || edge.target.kinds.is_empty()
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

/// Insert one binding name into `visible` and record it in the undo trail if newly added.
fn insert_visible_name<'a>(
    visible: &mut FxHashSet<WordText>,
    undo: &mut Vec<&'a WordText>,
    name: &'a WordText,
) {
    if !visible.contains(name) {
        visible.extend([name.clone()]);
        undo.push(name);
    }
}

/// Roll back names added to `visible` inside a scoped (`Absent`/`Count`/`MoreThan`) edge.
fn rollback_visible(visible: &mut FxHashSet<WordText>, undo: &mut Vec<&WordText>, mark: usize) {
    for name in undo.drain(mark..) {
        drop(visible.take(name));
    }
}

/// Construct a `PatternFault::Duplicate` error for a conflicting binding name.
fn duplicate_binding_fault(name: &WordText) -> PatternFault {
    PatternFault::Duplicate(name.clone())
}

/// Lower one concrete expanded node into a `StructuralMatch`.
fn lower_expanded<'a>(
    scope: &mut Resolution<'a>,
    tree: &'a ExpandedPattern,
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
        if !scope.bound.insert(name) {
            return Err(duplicate_binding_fault(name));
        }
        if let Some(&index) = scope.name_index.get(name) {
            if shape.capture != CaptureMode::Local {
                return Err(duplicate_binding_fault(name));
            }
            shape.capture = if index == 0 {
                CaptureMode::Project
            } else {
                CaptureMode::Operand(index.into())
            };
        }
    }
    for alias in &tree.self_aliases {
        if !scope.bound.insert(alias) {
            return Err(duplicate_binding_fault(alias));
        }
    }
    let prop_env = PropertyEnv {
        vocabulary: scope.vocabulary,
        node_count: scope.node_count,
        consts: scope.defs.consts,
        names: scope.names.as_slice(),
        aliases: scope.aliases,
        visible: &scope.visible,
    };
    let AppliedProperties =
        AppliedProperties::try_from((&prop_env, tree.properties.as_slice(), &mut shape))?;
    for name in tree.binds.iter().chain(&tree.self_aliases) {
        insert_visible_name(&mut scope.visible, &mut scope.visible_undo, name);
    }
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
        let visible_mark = scope.visible_undo.len();
        let resolved = resolve_edge(scope, &mut shape, edge)?;
        shape.edges.push(resolved);
        if scoped {
            rollback_visible(&mut scope.visible, &mut scope.visible_undo, visible_mark);
        }
    }
    Ok(shape)
}
