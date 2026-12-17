//! Local `subtree-class` verification: ensures class values stay within file-local selects and are dropped before emit.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::SubtreeServicePort;
use crate::expansion::types::BaseUses;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;

use crate::partition::concepts::columns::types::{
    EqualityPair, Locality, ResolvedColumn, StepReach,
};
use crate::partition::concepts::subtree::types::{ClassCheck, ClassReference, NodeKeys};
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SubtreeClassArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::NameText;

/// Determine whether a class identifier is confined to file-local computations.
#[derive(Debug)]
pub(super) struct SubtreeService<I, ColumnsOps> {
    /// Selected columns operations.
    columns: ColumnsOps,

    /// Shared with the locality solver.
    instruments: I,
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> SubtreeService<I, ColumnsOps> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(columns: ColumnsOps, instruments: I) -> Self {
        Self {
            columns,
            instruments,
        }
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> SubtreeServicePort
    for SubtreeService<I, ColumnsOps>
{
    fn subtree_class_has_node_keys(
        &self,
        steps: &Steps,
        subtree: &SubtreeClassArguments,
    ) -> NodeKeys {
        self.subtree_class_has_node_keys(steps, subtree)
    }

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
            if self.ancestry_bases_are_catalog(steps, origin) == ClassCheck::Escapes {
                return ClassCheck::Escapes;
            }
            let origin_idx = usize::from(origin);
            let Some(last) = self
                .columns
                .shape_columns(&steps[origin])
                .len()
                .checked_sub(1)
            else {
                return ClassCheck::Escapes;
            };
            let class_col = ColumnNumber::from(u32::try_from(last).unwrap_or(u32::MAX));
            let mut classes: Vec<Vec<ColumnNumber>> = vec![Vec::new(); steps[..].len()];
            if let Some(slot) = classes.get_mut(origin_idx) {
                slot.push(class_col);
            }
            for (place, call) in steps[..].iter().enumerate().skip(origin_idx + 1) {
                let step_num = StepNumber::from(place);
                let reads_any = self
                    .columns
                    .step_inputs_of(steps, step_num)
                    .iter()
                    .any(|&src| {
                        classes
                            .get(usize::from(src))
                            .is_some_and(|cols| !cols.is_empty())
                    });
                if !reads_any {
                    continue;
                }
                if self.columns.locality_at(local, step_num) != Locality::Local {
                    return ClassCheck::Escapes;
                }
                let OperatorCall::Select(select) = call else {
                    return ClassCheck::Escapes;
                };
                if select.count != CountMark::Unmarked {
                    return ClassCheck::Escapes;
                }
                let Some(carried) = self.carry_local_class(steps, select, &classes) else {
                    return ClassCheck::Escapes;
                };
                if let Some(slot) = classes.get_mut(place) {
                    *slot = carried;
                }
            }
            let dropped_before_emit = match &steps[rule] {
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

impl<ColumnsOps: ColumnsServicePort, I: Instruments> SubtreeService<I, ColumnsOps> {
    /// Verify all key columns of a `subtree-class` step carry `CellKind::Node`.
    fn subtree_class_has_node_keys(
        &self,
        steps: &Steps,
        subtree: &SubtreeClassArguments,
    ) -> NodeKeys {
        let id = NameText::from(subtree.id.as_ref());
        let from_ok =
            self.columns.find_column_kind(&steps[subtree.from], id).ok() == Some(CellKind::Node);
        let labels_ok = self
            .columns
            .find_column_kind(&steps[subtree.labels], id)
            .ok()
            == Some(CellKind::Node);
        let leaves_ok = self
            .columns
            .find_column_kind(&steps[subtree.leaves], id)
            .ok()
            == Some(CellKind::Node);
        let rel_shape = &steps[subtree.relation];
        let parent_ok = self
            .columns
            .find_column_kind(rel_shape, NameText::from(subtree.parent.as_ref()))
            .ok()
            == Some(CellKind::Node);
        let child_ok = self
            .columns
            .find_column_kind(rel_shape, NameText::from(subtree.child.as_ref()))
            .ok()
            == Some(CellKind::Node);
        if from_ok && labels_ok && leaves_ok && parent_ok && child_ok {
            NodeKeys::AllNodes
        } else {
            NodeKeys::NonNode
        }
    }
    /// Verify every base step feeding `origin` comes from the built-in catalog.
    fn ancestry_bases_are_catalog(&self, steps: &Steps, origin: StepNumber) -> ClassCheck {
        let origin_idx = usize::from(origin);
        let mut reached = vec![StepReach::Unreached; origin_idx + 1];
        if let Some(slot) = reached.get_mut(origin_idx) {
            *slot = StepReach::Reached;
        }
        for place in (0..=origin_idx).rev() {
            let step_num = StepNumber::from(place);
            if self.columns.reach_at(&reached, step_num) != StepReach::Reached {
                continue;
            }
            if matches!(steps[..].get(place), Some(OperatorCall::Base(_)))
                && !steps[BaseUses(step_num)]
                    .iter()
                    .all(|base| matches!(base, BaseUse::Catalog { .. }))
            {
                return ClassCheck::Escapes;
            }
            for &src in self.columns.step_inputs_of(steps, step_num) {
                if let Some(slot) = reached.get_mut(usize::from(src)) {
                    *slot = StepReach::Reached;
                }
            }
        }
        ClassCheck::Local
    }
    /// Verify every condition and projection item of `select` preserves class-column equivalence locally.
    fn carry_local_class(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        classes: &[Vec<ColumnNumber>],
    ) -> Option<Vec<ColumnNumber>> {
        for term in self.columns.flattened_condition(&select.condition) {
            if self.expr_reads_class(steps, select, term, classes) == ClassReference::Found {
                let EqualityPair { left, right } =
                    self.columns.equality_columns(steps, select, term).ok()?;
                if is_class_column(select, left, classes) != ClassReference::Found
                    || is_class_column(select, right, classes) != ClassReference::Found
                {
                    return None;
                }
            }
        }
        match &select.columns {
            SelectedColumns::All => Some(self.carry_all_select_columns(steps, select, classes)),
            SelectedColumns::Items(shared) => {
                let mut carried = Vec::new();
                for (idx, item) in shared.as_ref().iter().enumerate() {
                    if let PlanExpression::Column(col_ref) = &item.value
                        && let Some(resolved) = self
                            .columns
                            .resolve_select_column(steps, select, col_ref)
                            .ok()
                        && is_class_column(select, resolved, classes) == ClassReference::Found
                    {
                        carried.push(ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)));
                        continue;
                    }
                    if self.expr_reads_class(steps, select, &item.value, classes)
                        == ClassReference::Found
                    {
                        return None;
                    }
                }
                Some(carried)
            }
        }
    }
    /// Collect output column ordinals carrying class values for `select *`.
    fn carry_all_select_columns(
        &self,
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
            let col_count = self.columns.shape_columns(&steps[source.step]).len();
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
    /// Report whether `expr` references any tracked subtree class column.
    fn expr_reads_class(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        expr: &PlanExpression,
        classes: &[Vec<ColumnNumber>],
    ) -> ClassReference {
        let mut stack = vec![expr];
        while let Some(node) = stack.pop() {
            match node {
                PlanExpression::Column(col_ref) => {
                    if let Some(resolved) = self
                        .columns
                        .resolve_select_column(steps, select, col_ref)
                        .ok()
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
}
