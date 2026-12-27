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
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields, ProviderCapabilities};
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
        let DescendantScans { .. } =
            DescendantScans::try_from((clause, vocabulary, capabilities.multi_valued_fields))?;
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

/// Expand disjunctive patterns/`contains_self` with explicit field-multiplicity metadata,
/// allocating optional extra slots before resolving.
pub(crate) fn bind_clause_with_slots(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<BoundClauseSlots>, PatternFault> {
    bind_clause_with_slots_and_fields(
        defs,
        clause,
        extra_slots,
        vocabulary,
        node_count,
        multi_valued_fields,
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
        &mut scope.names,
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

/// Resolved edge metadata waiting for its target `StructuralMatch` to finish lowering.
struct PendingEdgeMeta<'a> {
    /// Resolved navigation axis.
    navigation: Navigation,
    /// Resolved quantifier seal.
    seal: Seal,
    /// Resolved wrapper or stop-kind path.
    through: EdgePath,
    /// Surface key specification.
    key: &'a EdgeKeySpec,
    /// Whether this edge scopes visibility (`Absent` / `Count` / `MoreThan`).
    scoped: ScopedEdge,
    /// Visibility undo-log mark captured before entering this edge's target.
    visible_mark: usize,
}

/// Whether an edge rolls back binding visibility after resolving its target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopedEdge {
    /// Bindings inside this edge remain visible to subsequent sibling edges.
    Unscoped,
    /// Bindings inside this edge are rolled back on exit.
    Scoped,
}

/// Active stack frame for iterative `resolve_shape` lowering (zero call-stack recursion).
struct ResolveFrame<'a> {
    /// Partially built `StructuralMatch` for this expanded pattern node.
    shape: StructuralMatch,
    /// Source expanded edges remaining to lower for `shape`.
    edges: &'a [ExpandedEdge],
    /// Index of the next edge in `edges` to lower.
    next_edge: usize,
    /// Pending resolved metadata for the child edge currently on top of the stack.
    pending: PendingEdgeSlot<'a>,
}

/// Optional pending child edge waiting on the child frame immediately above.
enum PendingEdgeSlot<'a> {
    /// No child edge currently active.
    Empty,
    /// Child edge waiting for its lowered `StructuralMatch`.
    Waiting(PendingEdgeMeta<'a>),
}

/// Lower the header (kinds, spatial, bindings, and inline properties) of one `ExpandedPattern`.
fn init_expanded_shape<'a>(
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
    Ok(shape)
}

/// Validate and resolve the header of one outgoing `ExpandedEdge` before lowering its target.
fn prepare_edge_meta<'a>(
    scope: &mut Resolution<'a>,
    parent_element: MatchElement,
    edge: &'a ExpandedEdge,
) -> Result<PendingEdgeMeta<'a>, PatternFault> {
    let token = matches!(parent_element, MatchElement::Token | MatchElement::Line);
    if parent_element == MatchElement::Line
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
    let scoped = if matches!(
        edge.seal,
        Quantifier::Absent | Quantifier::Count(_) | Quantifier::MoreThan(_)
    ) {
        ScopedEdge::Scoped
    } else {
        ScopedEdge::Unscoped
    };
    Ok(PendingEdgeMeta {
        navigation,
        seal,
        through,
        key: &edge.key,
        scoped,
        visible_mark: scope.visible_undo.len(),
    })
}

/// Finalize one lowered `StructuralEdge` against its `parent` shape and `meta`.
fn finish_resolved_edge(
    scope: &mut Resolution<'_>,
    parent: &mut StructuralMatch,
    meta: PendingEdgeMeta<'_>,
    mut target: StructuralMatch,
) -> Result<StructuralEdge, PatternFault> {
    let parent_element = parent.element;
    if target.element == MatchElement::File
        || (parent_element == MatchElement::Line
            && (target.element != MatchElement::Line
                || !matches!(meta.navigation, Navigation::Prev | Navigation::Next)
                || !matches!(meta.through, EdgePath::Direct)
                || target.line_spatial != LineSpatialFilter::Any))
        || (parent_element != MatchElement::Line && target.element == MatchElement::Line)
    {
        return Err(PatternFault::Element);
    }
    if matches!(
        meta.navigation,
        Navigation::Declaration | Navigation::Shadowed
    ) && (target.element != MatchElement::Node || !matches!(meta.through, EdgePath::Direct))
    {
        return Err(PatternFault::Element);
    }
    if matches!(meta.seal, Seal::Absent | Seal::Count(_) | Seal::MoreThan(_))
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
    let key = match meta.key {
        EdgeKeySpec::Unkeyed => EdgeKey::Unkeyed,
        EdgeKeySpec::By(prop_word) => {
            if !matches!(meta.navigation, Navigation::After | Navigation::Before) {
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
    if meta.scoped == ScopedEdge::Scoped {
        rollback_visible(
            &mut scope.visible,
            &mut scope.visible_undo,
            meta.visible_mark,
        );
    }
    Ok(StructuralEdge {
        navigation: meta.navigation,
        through: meta.through,
        seal: meta.seal,
        key,
        target,
    })
}

/// Specialize `op` field token edges into operator tag tests on a finished `StructuralMatch`.
fn specialize_op_tags(
    scope: &Resolution<'_>,
    shape: &mut StructuralMatch,
) -> Result<(), PatternFault> {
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
    Ok(())
}

/// Next step returned when inspecting the top `ResolveFrame` in `resolve_shape`.
enum NextResolveChild<'a> {
    /// Descend into the next unvisited edge target.
    Descend(&'a ExpandedPattern),
    /// All edges of the top frame are lowered; pop and finalize it.
    FinishFrame,
}

/// Resolve a concrete expanded pattern iteratively and specialize operator tags.
fn resolve_shape<'a>(
    scope: &mut Resolution<'a>,
    tree: &'a ExpandedPattern,
) -> Result<StructuralMatch, PatternFault> {
    let root_shape = init_expanded_shape(scope, tree)?;
    let mut stack = vec![ResolveFrame {
        shape: root_shape,
        edges: tree.edges.as_slice(),
        next_edge: 0,
        pending: PendingEdgeSlot::Empty,
    }];
    loop {
        let next_child = {
            let Some(frame) = stack.last_mut() else {
                return Err(PatternFault::Element);
            };
            if let Some(edge) = frame.edges.get(frame.next_edge) {
                frame.next_edge += 1;
                let meta = prepare_edge_meta(scope, frame.shape.element, edge)?;
                frame.pending = PendingEdgeSlot::Waiting(meta);
                NextResolveChild::Descend(&edge.target)
            } else {
                NextResolveChild::FinishFrame
            }
        };
        if let NextResolveChild::Descend(target_tree) = next_child {
            let child_shape = init_expanded_shape(scope, target_tree)?;
            stack.push(ResolveFrame {
                shape: child_shape,
                edges: target_tree.edges.as_slice(),
                next_edge: 0,
                pending: PendingEdgeSlot::Empty,
            });
            continue;
        }
        let Some(mut finished) = stack.pop() else {
            return Err(PatternFault::Element);
        };
        specialize_op_tags(scope, &mut finished.shape)?;
        let Some(parent) = stack.last_mut() else {
            return Ok(finished.shape);
        };
        let PendingEdgeSlot::Waiting(meta) =
            std::mem::replace(&mut parent.pending, PendingEdgeSlot::Empty)
        else {
            return Err(PatternFault::Element);
        };
        let resolved = finish_resolved_edge(scope, &mut parent.shape, meta, finished.shape)?;
        parent.shape.edges.push(resolved);
    }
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
