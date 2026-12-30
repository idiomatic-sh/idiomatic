//! Per-node shape header lowering, edge preparation, finalization, and op-tag specialization.

use super::super::constants::KEY_SLOT_PREFIX;
use super::super::types::{
    FinishEdgeCtx, KeyIndexability, KeySlotTarget, PendingEdgeMeta, PropertyEnv, Resolution,
    ScopedEdge, VisibleInsert,
};
use super::properties;
use super::resolve;
use super::scalar_domain;
use crate::pattern_plan::concepts::expanded_shape::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedPattern,
};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, Navigation, PatternFault,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{EdgeKeySpec, ElementClass, PatternPath, Quantifier};
use ryo_ryoql::query_tokens::types::WordText;
use std::ops::ControlFlow;

/// Allocate or reuse a dense key-only capture slot on `target.shape`.
pub(super) fn ensure_key_slot(target: &mut KeySlotTarget<'_>) -> Count {
    match target.shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
        CaptureMode::Local => {
            let index = Count::from(target.names.len());
            let mut label = String::with_capacity(24);
            label.push_str(KEY_SLOT_PREFIX);
            let digits = usize::from(index).to_string();
            label.push_str(&digits);
            target.names.push(WordText::from(label));
            target.shape.capture = CaptureMode::KeyOnly(index);
            index
        }
    }
}

/// Lower the header (`kinds`, `spatial`, bindings, inline properties) of one `ExpandedPattern`.
pub(super) fn init_expanded_shape<'a>(
    scope: &mut Resolution<'a>,
    tree: &'a ExpandedPattern,
) -> Result<StructuralMatch, PatternFault> {
    let kinds = resolve::resolve_expanded_kinds(
        scope.vocabulary,
        scope.node_count,
        tree.class,
        &tree.head,
    )?;
    let line_spatial = resolve::resolve_line_spatial(
        scope.vocabulary,
        scope.node_count,
        tree.class,
        &tree.spatial,
    )?;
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
        if !scope.bound.insert(name) {
            dup_bind = ControlFlow::Break(name);
            break;
        }
        if let Some(&index) = scope.name_index.get(name) {
            if shape.capture != CaptureMode::Local {
                dup_bind = ControlFlow::Break(name);
                break;
            }
            shape.capture = if index.0 == 0 {
                CaptureMode::Project
            } else {
                CaptureMode::Operand(index)
            };
        }
    }
    if let ControlFlow::Break(name) = dup_bind {
        return Err(PatternFault::Duplicate(name.clone()));
    }
    let mut dup_alias = ControlFlow::Continue(());
    for alias in &tree.self_aliases {
        if !scope.bound.insert(alias) {
            dup_alias = ControlFlow::Break(alias);
            break;
        }
    }
    if let ControlFlow::Break(alias) = dup_alias {
        return Err(PatternFault::Duplicate(alias.clone()));
    }
    let prop_env = PropertyEnv {
        vocabulary: scope.vocabulary,
        node_count: scope.node_count,
        consts: scope.defs.consts,
        names: scope.names.as_slice(),
        aliases: scope.aliases,
        visible: &scope.visible,
    };
    properties::apply_properties(&prop_env, tree.properties.as_slice(), &mut shape)?;
    for name in tree.binds.iter().chain(&tree.self_aliases) {
        if resolve::insert_visible(&mut scope.visible, name) == VisibleInsert::Inserted {
            scope.visible_undo.push(name);
        }
    }
    Ok(shape)
}

/// Validate and resolve the metadata of one outgoing `ExpandedEdge` before lowering its target.
pub(super) fn prepare_edge_meta<'a>(
    scope: &Resolution<'a>,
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
        ExpandedAxis::Field(name) => {
            Navigation::Field(resolve::lookup_field(scope.vocabulary, name)?)
        }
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
        Quantifier::Count(value) => Seal::Count(resolve::parse_count(value)?),
        Quantifier::MoreThan(value) => Seal::MoreThan(resolve::parse_count(value)?),
    };
    let through = match &edge.through {
        PatternPath::Outside(stops) => EdgePath::Outside(resolve::resolve_kinds(
            scope.vocabulary,
            scope.node_count,
            ElementClass::Node,
            stops.as_slice(),
        )?),
        PatternPath::Direct => EdgePath::Direct,
        PatternPath::Through(name) => resolve::resolve_wrapper(scope, name)?,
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
        visible_mark: Count(scope.visible_undo.len()),
    })
}

/// Finalize and validate one resolved child `StructuralEdge` against its parent shape.
pub(super) fn finish_resolved_edge(
    ctx: &mut FinishEdgeCtx<'_, '_>,
    meta: PendingEdgeMeta<'_>,
    mut target: StructuralMatch,
) -> Result<StructuralEdge, PatternFault> {
    let parent_element = ctx.parent.element;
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
        && let ControlFlow::Break(index) = resolve::first_capture(&target)
    {
        return Err(PatternFault::Binding(
            ctx.scope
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
            let property = scalar_domain::bind_property(prop_word)?;
            if scalar_domain::key_indexability(property) != KeyIndexability::Indexable {
                return Err(PatternFault::Element);
            }
            let mut owner_target = KeySlotTarget {
                names: &mut ctx.scope.names,
                shape: ctx.parent,
            };
            let owner = ensure_key_slot(&mut owner_target);
            let mut sibling_target = KeySlotTarget {
                names: &mut ctx.scope.names,
                shape: &mut target,
            };
            let sibling = ensure_key_slot(&mut sibling_target);
            EdgeKey::Equal {
                sibling,
                owner,
                property,
            }
        }
    };
    if meta.scoped == ScopedEdge::Scoped {
        for name in ctx.scope.visible_undo.drain(meta.visible_mark.0..) {
            drop(ctx.scope.visible.take(name));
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

/// Specialize `op` field token edges on `shape` into operator tag tests.
pub(super) fn specialize_op_tags(
    vocabulary: &KindVocabulary,
    shape: &mut StructuralMatch,
) -> Result<(), PatternFault> {
    if let Some(index) = vocabulary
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
            resolve::refine_tag(&mut shape.tests, edge.target.kinds.as_slice());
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
