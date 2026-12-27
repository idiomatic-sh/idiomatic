//! Cohesive per-node shape resolution state and methods for concrete expanded patterns.

use super::keys;
use super::resolve::{
    VisibleInsert, collect_join_slots, count, first_capture, insert_visible_word, refine_tag,
    resolve_expanded_kinds, resolve_extent, resolve_field, resolve_kinds, resolve_line_spatial,
    resolve_wrapper,
};
use super::{BoundClauseSlots, RuleDefs};
use crate::pattern_plan::concepts::conditions::schema::{
    AssignedSlot, BoundCondition, BoundOrGroups, ConditionEnv,
};
use crate::pattern_plan::concepts::expand::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedPattern, SelfAliasMap,
};
use crate::pattern_plan::concepts::invert::schema::InvertedRoot;
use crate::pattern_plan::concepts::properties::schema::{AppliedProperties, PropertyEnv};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::{
    BoundProperty, BoundSuppression, CheckedOrGroup, CheckedRegexGuard, EnclosingSeal,
    KeyIndexability,
};
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchClause, MatchElement, Navigation,
    PatternFault, PolicyScope, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_relations::description::types::{FieldCode, KindBits};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_ryoql::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternPath, Quantifier, WrittenClause,
    WrittenSuppression,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::ControlFlow;

/// Whether an edge rolls back binding visibility after resolving its target.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopedEdge {
    /// Bindings inside this edge remain visible to subsequent sibling edges.
    Unscoped,
    /// Bindings inside this edge are rolled back on exit.
    Scoped,
}

/// Resolved edge metadata waiting for its target `StructuralMatch` to finish lowering.
pub(super) struct PendingEdgeMeta<'a> {
    /// Resolved navigation axis.
    pub(super) navigation: Navigation,
    /// Resolved quantifier seal.
    pub(super) seal: Seal,
    /// Resolved wrapper or stop-kind path.
    pub(super) through: EdgePath,
    /// Surface key specification.
    pub(super) key: &'a EdgeKeySpec,
    /// Whether this edge scopes visibility (`Absent` / `Count` / `MoreThan`).
    pub(super) scoped: ScopedEdge,
    /// Visibility undo-log mark captured before entering this edge's target.
    pub(super) visible_mark: usize,
}

/// Resolution state for one concrete expanded clause.
pub(super) struct Resolution<'a> {
    /// Original parsed shared declarations.
    pub(super) defs: RuleDefs<'a>,
    /// Provider supplying all numeric coordinates.
    pub(super) vocabulary: &'a KindVocabulary,
    /// Beginning of the token range.
    pub(super) node_count: Count,
    /// Captures read by the terminal or correlated inline joins.
    pub(super) names: Vec<WordText>,
    /// Pre-indexed slot lookup for user-declared capture names in `names`.
    pub(super) name_index: FxHashMap<WordText, usize>,
    /// Self-match alias map (`alias -> canonical`).
    pub(super) aliases: &'a BTreeMap<WordText, WordText>,
    /// Captured variables borrowed from the expanded clause tree.
    pub(super) bound: FxHashSet<&'a WordText>,
    /// Enclosing and earlier positive sibling captures currently visible to nested inline joins.
    pub(super) visible: FxHashSet<WordText>,
    /// Undo log of names inserted into `visible` for zero-clone scoped rollback.
    pub(super) visible_undo: Vec<&'a WordText>,
}

impl<'a> Resolution<'a> {
    /// Resolve one vocabulary kind spelling without interning.
    pub(super) fn lookup_kind(&self, word: &WordText) -> Result<KindBits, PatternFault> {
        let index = self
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
    pub(super) fn lookup_node_kind(&self, word: &WordText) -> Result<KindBits, PatternFault> {
        let kind = self.lookup_kind(word)?;
        if usize::from(u16::from(kind)) >= usize::from(self.node_count) {
            return Err(PatternFault::Element);
        }
        Ok(kind)
    }

    /// Resolve one edge-role field spelling.
    pub(super) fn lookup_field(&self, word: &WordText) -> Result<FieldCode, PatternFault> {
        let index = self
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

    /// Allocate an internal key-only slot when an anonymous node participates in an explicit `by <prop>` key.
    fn ensure_key_slot(&mut self, shape: &mut StructuralMatch) -> Count {
        match shape.capture {
            CaptureMode::Project => Count(0),
            CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
            CaptureMode::Local => {
                let index = Count::from(self.names.len());
                let mut label = String::with_capacity(24);
                label.push_str("__key_slot_");
                if write!(label, "{}", usize::from(index)).is_err() {
                    // Writing to an in-memory String is infallible.
                }
                self.names.push(WordText::from(label));
                shape.capture = CaptureMode::KeyOnly(index);
                index
            }
        }
    }

    /// Lower the header (kinds, spatial, bindings, and inline properties) of one `ExpandedPattern`.
    pub(super) fn init_expanded_shape(
        &mut self,
        tree: &'a ExpandedPattern,
    ) -> Result<StructuralMatch, PatternFault> {
        let kinds = resolve_expanded_kinds(self, tree.class, &tree.head)?;
        let line_spatial = resolve_line_spatial(self, tree.class, &tree.spatial)?;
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
        let mut dup_bind = ControlFlow::Continue(());
        for name in &tree.binds {
            if !self.bound.insert(name) {
                dup_bind = ControlFlow::Break(name);
                break;
            }
            if let Some(&index) = self.name_index.get(name) {
                if shape.capture != CaptureMode::Local {
                    dup_bind = ControlFlow::Break(name);
                    break;
                }
                shape.capture = if index == 0 {
                    CaptureMode::Project
                } else {
                    CaptureMode::Operand(index.into())
                };
            }
        }
        if let ControlFlow::Break(name) = dup_bind {
            return Err(PatternFault::Duplicate(name.clone()));
        }
        let mut dup_alias = ControlFlow::Continue(());
        for alias in &tree.self_aliases {
            if !self.bound.insert(alias) {
                dup_alias = ControlFlow::Break(alias);
                break;
            }
        }
        if let ControlFlow::Break(alias) = dup_alias {
            return Err(PatternFault::Duplicate(alias.clone()));
        }
        let prop_env = PropertyEnv {
            vocabulary: self.vocabulary,
            node_count: self.node_count,
            consts: self.defs.consts,
            names: self.names.as_slice(),
            aliases: self.aliases,
            visible: &self.visible,
        };
        let AppliedProperties =
            AppliedProperties::try_from((&prop_env, tree.properties.as_slice(), &mut shape))?;
        for name in tree.binds.iter().chain(&tree.self_aliases) {
            if insert_visible_word(&mut self.visible, name) == VisibleInsert::Inserted {
                self.visible_undo.push(name);
            }
        }
        Ok(shape)
    }

    /// Validate and resolve the header of one outgoing `ExpandedEdge` before lowering its target.
    pub(super) fn prepare_edge_meta(
        &self,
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
            ExpandedAxis::Field(name) => Navigation::Field(resolve_field(self, name)?),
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
                EdgePath::Outside(resolve_kinds(self, ElementClass::Node, stops)?)
            }
            PatternPath::Direct => EdgePath::Direct,
            PatternPath::Through(name) => resolve_wrapper(self, name)?,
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
            visible_mark: self.visible_undo.len(),
        })
    }

    /// Finalize one lowered `StructuralEdge` against its `parent` shape and `meta`.
    pub(super) fn finish_resolved_edge(
        &mut self,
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
                self.names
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
                let owner = self.ensure_key_slot(parent);
                let sibling = self.ensure_key_slot(&mut target);
                EdgeKey::Equal {
                    sibling,
                    owner,
                    property,
                }
            }
        };
        if meta.scoped == ScopedEdge::Scoped {
            for name in self.visible_undo.drain(meta.visible_mark..) {
                drop(self.visible.take(name));
            }
        }
        Ok(StructuralEdge {
            navigation: meta.navigation,
            through: meta.through,
            seal: meta.seal,
            key,
            target,
        })
    }

    /// Return the first unbound initial slot name, if any.
    fn first_missing_binding(&self, initial_name_count: usize) -> ControlFlow<&WordText> {
        for name in self.names.iter().take(initial_name_count) {
            if !self.bound.contains(name) {
                return ControlFlow::Break(name);
            }
        }
        ControlFlow::Continue(())
    }

    /// Specialize `op` field token edges into operator tag tests on a finished `StructuralMatch`.
    pub(super) fn specialize_op_tags(
        &self,
        shape: &mut StructuralMatch,
    ) -> Result<(), PatternFault> {
        if let Some(index) = self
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
}

/// Optional pending child edge waiting on the child frame immediately above.
enum PendingEdgeSlot<'a> {
    /// No child edge currently active.
    Empty,
    /// Child edge waiting for its lowered `StructuralMatch`.
    Waiting(PendingEdgeMeta<'a>),
}

/// Active stack frame for iterative shape lowering (zero call-stack recursion).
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

/// Next step returned when inspecting the top `ResolveFrame`.
enum NextResolveChild<'a> {
    /// Descend into the next unvisited edge target.
    Descend(&'a ExpandedPattern),
    /// All edges of the top frame are lowered; pop and finalize it.
    FinishFrame,
}

/// Cohesive iterative shape resolver mutating `Resolution` without recursion.
struct ShapeResolver<'a, 'b>(&'b mut Resolution<'a>);

impl<'a> ShapeResolver<'a, '_> {
    /// Resolve a concrete expanded pattern iteratively and specialize operator tags.
    fn resolve(&mut self, tree: &'a ExpandedPattern) -> Result<StructuralMatch, PatternFault> {
        let root_shape = self.0.init_expanded_shape(tree)?;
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
                    let meta = self.0.prepare_edge_meta(frame.shape.element, edge)?;
                    frame.pending = PendingEdgeSlot::Waiting(meta);
                    NextResolveChild::Descend(&edge.target)
                } else {
                    NextResolveChild::FinishFrame
                }
            };
            if let NextResolveChild::Descend(target_tree) = next_child {
                let child_shape = self.0.init_expanded_shape(target_tree)?;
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
            self.0.specialize_op_tags(&mut finished.shape)?;
            let Some(parent) = stack.last_mut() else {
                return Ok(finished.shape);
            };
            let PendingEdgeSlot::Waiting(meta) =
                std::mem::replace(&mut parent.pending, PendingEdgeSlot::Empty)
            else {
                return Err(PatternFault::Element);
            };
            let resolved = self
                .0
                .finish_resolved_edge(&mut parent.shape, meta, finished.shape)?;
            parent.shape.edges.push(resolved);
        }
    }
}

/// Bind one concrete non-disjunctive clause to dense capture slots and provider coordinates.
pub(super) fn bind_expanded_clause(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    expanded_root: &ExpandedPattern,
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<BoundClauseSlots, PatternFault> {
    let SelfAliasMap(aliases) = SelfAliasMap::from(expanded_root);
    let primary_emit = match aliases.get(&clause.emit) {
        Some(target) => target.clone(),
        None => clause.emit.clone(),
    };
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
    let mut root = ShapeResolver(&mut scope).resolve(expanded_root)?;
    if matches!(root.element, MatchElement::Node | MatchElement::Element) && root.kinds.is_empty() {
        return Err(PatternFault::Element);
    }
    if let ControlFlow::Break(name) = scope.first_missing_binding(initial_name_count) {
        return Err(PatternFault::Binding(name.clone()));
    }
    let InvertedRoot = InvertedRoot::from((
        &mut root,
        conditions.as_slice(),
        vocabulary,
        node_count,
        multi_valued_fields,
    ));
    let mut key_target = keys::KeyInferTarget {
        shape: &mut root,
        names: &mut scope.names,
    };
    keys::infer_edge_keys(
        &mut key_target,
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
