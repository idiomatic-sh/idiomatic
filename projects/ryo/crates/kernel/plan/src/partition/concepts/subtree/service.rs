//! Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.
use super::interface::SubtreeServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::lower::types::RuleEmit;
use crate::partition::concepts::columns::service as columns;
use crate::partition::concepts::columns::types::{
    EqualityPair, Locality, ResolvedColumn, StepReach,
};
use crate::partition::concepts::subtree::types::{ClassCheck, ClassReference, NodeKeys};
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::service as operator_catalog;
use ryo_operators::{
    CountMark, OperatorCall, PlanExpression, RuleOrdinal, SelectArguments, SelectedColumns,
    StepNumber, SubtreeClassArguments,
};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, NameText};

/// Verify all key columns of a `subtree-class` step carry `CellKind::Node`.
pub(crate) fn subtree_class_has_node_keys(
    steps: &Steps,
    subtree: &SubtreeClassArguments,
) -> NodeKeys {
    let id = NameText::from(subtree.id.as_ref());
    let from_ok = columns::find_column_kind(expansion::shape(steps, subtree.from), id)
        == Some(CellKind::Node);
    let labels_ok = columns::find_column_kind(expansion::shape(steps, subtree.labels), id)
        == Some(CellKind::Node);
    let leaves_ok = columns::find_column_kind(expansion::shape(steps, subtree.leaves), id)
        == Some(CellKind::Node);
    let rel_shape = expansion::shape(steps, subtree.relation);
    let parent_ok = columns::find_column_kind(rel_shape, NameText::from(subtree.parent.as_ref()))
        == Some(CellKind::Node);
    let child_ok = columns::find_column_kind(rel_shape, NameText::from(subtree.child.as_ref()))
        == Some(CellKind::Node);
    if from_ok && labels_ok && leaves_ok && parent_ok && child_ok {
        NodeKeys::AllNodes
    } else {
        NodeKeys::NonNode
    }
}

/// Determine whether a class identifier is confined to file-local computations.
#[derive(Debug)]
pub(super) struct SubtreeService<I> {
    /// Shared with the locality solver.
    instruments: I,
}

impl<I: Instruments> SubtreeService<I> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SubtreeServicePort for SubtreeService<I> {
    /// Verify a `subtree-class` step's class column is only compared within file-local selects and dropped before emit.
    fn is_local_class(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        local: &[Locality],
        origin: StepNumber,
    ) -> ClassCheck {
        let point = concat!(module_path!(), stringify!(::is_local_class)).into();
        self.instruments.measure(point, || {
            if ancestry_bases_are_catalog(steps, origin) == ClassCheck::Escapes {
                return ClassCheck::Escapes;
            }
            let origin_idx = usize::from(origin);
            let Some(last) = columns::shape_columns(expansion::shape(steps, origin))
                .len()
                .checked_sub(1)
            else {
                return ClassCheck::Escapes;
            };
            let class_col = ColumnNumber::from(u32::try_from(last).unwrap_or(u32::MAX));
            let mut classes: Vec<Vec<ColumnNumber>> =
                vec![Vec::new(); crate::expansion::service::calls(steps).len()];
            if let Some(slot) = classes.get_mut(origin_idx) {
                slot.push(class_col);
            }
            for (place, call) in expansion::calls(steps)
                .iter()
                .enumerate()
                .skip(origin_idx + 1)
            {
                let step_num = StepNumber::from(place);
                let reads_any = columns::step_inputs_of(steps, step_num).iter().any(|&src| {
                    classes
                        .get(usize::from(src))
                        .is_some_and(|cols| !cols.is_empty())
                });
                if !reads_any {
                    continue;
                }
                if columns::locality_at(local, step_num) != Locality::Local {
                    return ClassCheck::Escapes;
                }
                let OperatorCall::Select(select) = call else {
                    return ClassCheck::Escapes;
                };
                if select.count != CountMark::Unmarked {
                    return ClassCheck::Escapes;
                }
                let Some(carried) = carry_local_class(steps, select, &classes) else {
                    return ClassCheck::Escapes;
                };
                if let Some(slot) = classes.get_mut(place) {
                    *slot = carried;
                }
            }
            let dropped_before_emit = match expansion::emit(steps, rule) {
                RuleEmit::Written(written) => classes
                    .get(usize::from(written.step))
                    .is_none_or(Vec::is_empty),
                RuleEmit::Unwritten => true,
            };
            if dropped_before_emit {
                ClassCheck::Local
            } else {
                ClassCheck::Escapes
            }
        })
    }
}

/// Verify every base step feeding `origin` comes from the built-in catalog.
fn ancestry_bases_are_catalog(steps: &Steps, origin: StepNumber) -> ClassCheck {
    let origin_idx = usize::from(origin);
    let mut reached = vec![StepReach::Unreached; origin_idx + 1];
    if let Some(slot) = reached.get_mut(origin_idx) {
        *slot = StepReach::Reached;
    }
    for place in (0..=origin_idx).rev() {
        let step_num = StepNumber::from(place);
        if columns::reach_at(&reached, step_num) != StepReach::Reached {
            continue;
        }
        if matches!(
            crate::expansion::service::calls(steps).get(place),
            Some(OperatorCall::Base(_))
        ) && !expansion::bases(steps, step_num)
            .iter()
            .all(|base| matches!(base, BaseUse::Catalog { .. }))
        {
            return ClassCheck::Escapes;
        }
        for &src in columns::step_inputs_of(steps, step_num) {
            if let Some(slot) = reached.get_mut(usize::from(src)) {
                *slot = StepReach::Reached;
            }
        }
    }
    ClassCheck::Local
}

/// Verify every condition and projection item of `select` preserves class-column equivalence locally.
fn carry_local_class(
    steps: &Steps,
    select: &SelectArguments,
    classes: &[Vec<ColumnNumber>],
) -> Option<Vec<ColumnNumber>> {
    for term in columns::flattened_condition(&select.condition) {
        if expr_reads_class(steps, select, term, classes) == ClassReference::Found {
            let EqualityPair { left, right } = columns::equality_columns(steps, select, term)?;
            if is_class_column(select, left, classes) != ClassReference::Found
                || is_class_column(select, right, classes) != ClassReference::Found
            {
                return None;
            }
        }
    }
    match &select.columns {
        SelectedColumns::All => Some(carry_all_select_columns(steps, select, classes)),
        SelectedColumns::Items(shared) => {
            let mut carried = Vec::new();
            for (idx, item) in operator_catalog::items(shared).iter().enumerate() {
                if let PlanExpression::Column(col_ref) = &item.value
                    && let Some(resolved) = columns::resolve_select_column(steps, select, col_ref)
                    && is_class_column(select, resolved, classes) == ClassReference::Found
                {
                    carried.push(ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)));
                    continue;
                }
                if expr_reads_class(steps, select, &item.value, classes) == ClassReference::Found {
                    return None;
                }
            }
            Some(carried)
        }
    }
}

/// Collect output column ordinals carrying class values for `select *`.
fn carry_all_select_columns(
    steps: &Steps,
    select: &SelectArguments,
    classes: &[Vec<ColumnNumber>],
) -> Vec<ColumnNumber> {
    let mut carried = Vec::new();
    let mut out_col = 0_usize;
    for source in &select.sources {
        let src_classes = classes
            .get(usize::from(source.step))
            .map_or(&[][..], Vec::as_slice);
        let col_count = columns::shape_columns(expansion::shape(steps, source.step)).len();
        for offset in 0..col_count {
            let src_col = ColumnNumber::from(u32::try_from(offset).unwrap_or(u32::MAX));
            if src_classes.contains(&src_col) {
                carried.push(ColumnNumber::from(
                    u32::try_from(out_col).unwrap_or(u32::MAX),
                ));
            }
            out_col += 1;
        }
    }
    carried
}

/// Report whether a resolved column carries a tracked subtree class.
fn is_class_column(
    select: &SelectArguments,
    resolved: ResolvedColumn,
    classes: &[Vec<ColumnNumber>],
) -> ClassReference {
    let Some(src) = select.sources.get(usize::from(resolved.source)) else {
        return ClassReference::Absent;
    };
    let present = classes
        .get(usize::from(src.step))
        .is_some_and(|cols| cols.contains(&resolved.column));
    if present {
        ClassReference::Found
    } else {
        ClassReference::Absent
    }
}

/// Report whether `expr` references any tracked subtree class column.
fn expr_reads_class(
    steps: &Steps,
    select: &SelectArguments,
    expr: &PlanExpression,
    classes: &[Vec<ColumnNumber>],
) -> ClassReference {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col_ref) => {
                if let Some(resolved) = columns::resolve_select_column(steps, select, col_ref)
                    && is_class_column(select, resolved, classes) == ClassReference::Found
                {
                    return ClassReference::Found;
                }
            }
            PlanExpression::List(items) => stack.extend(items),
            PlanExpression::Call(call) => stack.extend(&call.arguments),
            PlanExpression::Compare(cmp) => {
                stack.push(&cmp.left);
                stack.push(&cmp.right);
            }
            PlanExpression::And(pair)
            | PlanExpression::Or(pair)
            | PlanExpression::In(pair)
            | PlanExpression::NotIn(pair) => {
                stack.push(&pair.left);
                stack.push(&pair.right);
            }
            PlanExpression::Not(inner) => stack.push(inner),
            PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
        }
    }
    ClassReference::Absent
}
