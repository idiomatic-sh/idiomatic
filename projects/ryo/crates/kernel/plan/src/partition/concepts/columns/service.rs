//! Shared column lookup, step indexing, and select expression resolution helpers.

use super::interface::ColumnsServicePort;
use super::interface::UnresolvedColumns;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::{
    Constantness, EqualityPair, Locality, ResolvedColumn, ShapeMatch, StepReach, SubjectUse,
};
use crate::partition::types::{CrossingKey, KeyBytes};
use instrumentation::Instruments;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_table::table::types::ShapeColumn;
use std::collections::BTreeSet;

/// Merge one downstream observation into the subject-use lattice.
fn observe_subject(state: &mut SubjectUse, column: Option<ColumnNumber>) {
    let seen = column.map_or(SubjectUse::Whole, SubjectUse::File);
    *state = match (*state, seen) {
        (SubjectUse::Unseen, next) => next,
        (SubjectUse::File(prev), SubjectUse::File(next)) if prev == next => SubjectUse::File(prev),
        (SubjectUse::Whole, _)
        | (SubjectUse::File(_), SubjectUse::Whole | SubjectUse::File(_) | SubjectUse::Unseen) => {
            SubjectUse::Whole
        }
    };
}

/// Resolve which crossing columns preserve the file subject.
#[derive(Debug)]
pub(super) struct ColumnsService<I> {
    /// Shared with the enclosing rule cut.
    instruments: I,
}

impl<I: Instruments> ColumnsService<I> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ColumnsServicePort for ColumnsService<I> {
    fn shape_columns<'v>(&self, step_shape: &'v Shape) -> &'v [ShapeColumn] {
        shape_columns(step_shape)
    }
    fn shape_column<'v>(
        &self,
        step_shape: &'v Shape,
        col: ColumnNumber,
    ) -> Result<&'v ShapeColumn, UnresolvedColumns> {
        shape_column(step_shape, col).ok_or(UnresolvedColumns)
    }
    fn step_inputs_of<'v>(&self, steps: &'v Steps, step: StepNumber) -> &'v [StepNumber] {
        step_inputs_of(steps, step)
    }
    fn locality_at(&self, local: &[Locality], step: StepNumber) -> Locality {
        locality_at(local, step)
    }
    fn reach_at(&self, reached: &[StepReach], step: StepNumber) -> StepReach {
        reach_at(reached, step)
    }
    fn constant_at(&self, literal: &[Constantness], step: StepNumber) -> Constantness {
        constant_at(literal, step)
    }
    fn flattened_condition<'v>(&self, condition: &'v RowCondition) -> Vec<&'v PlanExpression> {
        flattened_condition(condition)
    }
    fn equality_columns(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        term: &PlanExpression,
    ) -> Result<EqualityPair, UnresolvedColumns> {
        equality_columns(steps, select, term).ok_or(UnresolvedColumns)
    }
    fn symbol_literal_equality(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        term: &PlanExpression,
        target: Count,
    ) -> Result<CrossingKey, UnresolvedColumns> {
        symbol_literal_equality(steps, select, term, target).ok_or(UnresolvedColumns)
    }
    fn select_output_column(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        col: ColumnNumber,
    ) -> Result<ResolvedColumn, UnresolvedColumns> {
        select_output_column(steps, select, col).ok_or(UnresolvedColumns)
    }
    fn resolve_select_column(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        col_ref: &ExpressionColumn,
    ) -> Result<ResolvedColumn, UnresolvedColumns> {
        resolve_select_column(steps, select, col_ref).ok_or(UnresolvedColumns)
    }
    fn same_column_names(&self, left: &Shape, right: &Shape) -> ShapeMatch {
        same_column_names(left, right)
    }
    fn find_column_index(
        &self,
        step_shape: &Shape,
        name: NameText<'_>,
    ) -> Result<ColumnNumber, UnresolvedColumns> {
        find_column_index(step_shape, name).ok_or(UnresolvedColumns)
    }
    fn find_column_kind(
        &self,
        step_shape: &Shape,
        name: NameText<'_>,
    ) -> Result<CellKind, UnresolvedColumns> {
        find_column_kind(step_shape, name).ok_or(UnresolvedColumns)
    }

    /// Propagate final file-subject column backward to crossing inputs.
    fn compute_subject_scopes(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        cut: &BTreeSet<StepNumber>,
    ) -> Vec<SubjectUse> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::compute_subject_scopes)).into(),
            || {
                let count = steps[..].len();
                let mut uses = vec![SubjectUse::Unseen; count];
                if let RuleEmit::Written(written) = &steps[rule] {
                    let emit_shape = &steps[written.step];
                    let col =
                        find_column_index(emit_shape, NameText::from(written.subject.as_ref()))
                            .filter(|&found| {
                                shape_column(emit_shape, found)
                                    .is_some_and(|item| item.kind == CellKind::File)
                            });
                    if let Some(slot) = uses.get_mut(usize::from(written.step)) {
                        observe_subject(slot, col);
                    }
                }
                for place in (0..count).rev() {
                    let step_num = StepNumber::from(place);
                    let step_inputs = step_inputs_of(steps, step_num);
                    if cut.contains(&step_num) || step_inputs.is_empty() {
                        continue;
                    }
                    match uses.get(place).copied().unwrap_or(SubjectUse::Unseen) {
                        SubjectUse::Unseen => {}
                        SubjectUse::Whole => {
                            for &src in step_inputs {
                                if let Some(slot) = uses.get_mut(usize::from(src)) {
                                    observe_subject(slot, None);
                                }
                            }
                        }
                        SubjectUse::File(col) => {
                            let mapped = subject_input_columns(steps, step_num, col);
                            for (&src, key) in step_inputs.iter().zip(mapped) {
                                if let Some(slot) = uses.get_mut(usize::from(src)) {
                                    observe_subject(slot, key);
                                }
                            }
                        }
                    }
                }
                uses
            },
        )
    }
}

/// Map a preserved file-subject output column back to each direct input step of `place`.
fn subject_input_columns(
    steps: &Steps,
    place: StepNumber,
    col: ColumnNumber,
) -> Vec<Option<ColumnNumber>> {
    let step_inputs = step_inputs_of(steps, place);
    let mut out = vec![None; step_inputs.len()];
    if step_inputs.is_empty() {
        return out;
    }
    let Some(call) = steps[..].get(usize::from(place)) else {
        return out;
    };
    if let OperatorCall::Select(select) = call {
        if let Some(resolved) = select_output_column(steps, select, col)
            && resolved.kind == CellKind::File
            && let Some(src_entry) = select.sources.get(usize::from(resolved.source))
            && let Some(slot) = step_inputs.iter().position(|&step| step == src_entry.step)
            && let Some(cell) = out.get_mut(slot)
        {
            *cell = Some(resolved.column);
        }
        return out;
    }
    let Some(col_name) =
        shape_column(&steps[place], col).map(|col_item| NameText::from(col_item.name.as_ref()))
    else {
        return out;
    };
    for (slot, &src) in step_inputs.iter().enumerate() {
        if let Some(cell) = out.get_mut(slot) {
            *cell = map_non_select_subject(steps, call, src, col, col_name);
        }
    }
    out
}

/// Map a preserved file-subject column for a non-select operator back to one input step.
fn map_non_select_subject(
    steps: &Steps,
    call: &OperatorCall,
    src: StepNumber,
    col: ColumnNumber,
    col_name: NameText<'_>,
) -> Option<ColumnNumber> {
    let src_shape = &steps[src];
    let inherited = || {
        find_column_index(src_shape, col_name).filter(|&found| {
            shape_column(src_shape, found).is_some_and(|item| item.kind == CellKind::File)
        })
    };
    if matches!(call, OperatorCall::Union(_) | OperatorCall::Project(_)) {
        inherited()
    } else if matches!(
        call,
        OperatorCall::Capture(_)
            | OperatorCall::Extend(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_)
    ) {
        (shape_column(src_shape, col).map(|item| item.kind) == Some(CellKind::File)).then_some(col)
    } else if let OperatorCall::Axis(axis) = call
        && axis.from == src
        && axis.domain != src
        && axis.relation != src
    {
        inherited()
    } else if let OperatorCall::GroupCount(args) = call {
        args.keys
            .iter()
            .any(|key| NameText::from(key.as_ref()) == col_name)
            .then(inherited)
            .flatten()
    } else if let OperatorCall::GroupDigest(args) = call {
        args.keys
            .iter()
            .any(|key| NameText::from(key.as_ref()) == col_name)
            .then(inherited)
            .flatten()
    } else if let OperatorCall::Antijoin(anti) = call
        && anti.left != anti.right
    {
        if anti.left == src {
            inherited()
        } else {
            let (_, right_key) = anti
                .left_on
                .iter()
                .zip(&anti.right_on)
                .find(|(left_key, _)| NameText::from(left_key.as_ref()) == col_name)?;
            find_column_index(src_shape, NameText::from(right_key.as_ref())).filter(|&found| {
                shape_column(src_shape, found).is_some_and(|item| item.kind == CellKind::File)
            })
        }
    } else {
        None
    }
}

/// Borrow the admitted columns of a [`Shape`].
fn shape_columns(step_shape: &Shape) -> &[ShapeColumn] {
    step_shape.as_ref()
}

/// Borrow one admitted column by [`ColumnNumber`].
fn shape_column(step_shape: &Shape, col: ColumnNumber) -> Option<&ShapeColumn> {
    let idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    shape_columns(step_shape).get(idx)
}

/// Borrow the direct input steps of `step`.
fn step_inputs_of(steps: &Steps, step: StepNumber) -> &[StepNumber] {
    steps
        .as_ref()
        .inputs
        .get(usize::from(step))
        .map_or(&[], Vec::as_slice)
}

/// Read a step's locality classification without indexing panic.
fn locality_at(local: &[Locality], step: StepNumber) -> Locality {
    local
        .get(usize::from(step))
        .copied()
        .unwrap_or(Locality::Wide)
}

/// Read a step's reachability mark without indexing panic.
fn reach_at(reached: &[StepReach], step: StepNumber) -> StepReach {
    reached
        .get(usize::from(step))
        .copied()
        .unwrap_or(StepReach::Unreached)
}

/// Read a step's constantness mark without indexing panic.
fn constant_at(literal: &[Constantness], step: StepNumber) -> Constantness {
    literal
        .get(usize::from(step))
        .copied()
        .unwrap_or(Constantness::Varied)
}

/// Flatten top-level `And` conjuncts of a select condition.
fn flattened_condition(condition: &RowCondition) -> Vec<&PlanExpression> {
    let RowCondition::Tested(cond) = condition else {
        return Vec::new();
    };
    let mut terms = Vec::new();
    let mut stack = vec![cond.as_ref()];
    while let Some(node) = stack.pop() {
        if let PlanExpression::And(pair) = node {
            stack.push(&pair.right);
            stack.push(&pair.left);
        } else {
            terms.push(node);
        }
    }
    terms
}

/// Match a column-to-column equality comparison and resolve both sides.
fn equality_columns(
    steps: &Steps,
    select: &SelectArguments,
    term: &PlanExpression,
) -> Option<EqualityPair> {
    let PlanExpression::Compare(cmp) = term else {
        return None;
    };
    if cmp.comparator != Comparator::Equal {
        return None;
    }
    let (PlanExpression::Column(left), PlanExpression::Column(right)) =
        (cmp.left.as_ref(), cmp.right.as_ref())
    else {
        return None;
    };
    Some(EqualityPair {
        left: resolve_select_column(steps, select, left)?,
        right: resolve_select_column(steps, select, right)?,
    })
}

/// Match `col = "text"` or `"text" = col` for a symbol column on source slot `target`.
fn symbol_literal_equality(
    steps: &Steps,
    select: &SelectArguments,
    term: &PlanExpression,
    target: Count,
) -> Option<CrossingKey> {
    let PlanExpression::Compare(cmp) = term else {
        return None;
    };
    if cmp.comparator != Comparator::Equal {
        return None;
    }
    match (cmp.left.as_ref(), cmp.right.as_ref()) {
        (PlanExpression::Column(col_ref), PlanExpression::Literal(PlanConstant::Text(lit)))
        | (PlanExpression::Literal(PlanConstant::Text(lit)), PlanExpression::Column(col_ref)) => {
            let resolved = resolve_select_column(steps, select, col_ref)?;
            (resolved.source == target && resolved.kind == CellKind::Symbol).then(|| CrossingKey {
                column: resolved.column,
                text: KeyBytes::from(TextBytes::from(lit.as_ref().as_bytes())),
            })
        }
        _ => None,
    }
}

/// Resolve a select's `col` output column if it directly copies a source column.
fn select_output_column(
    steps: &Steps,
    select: &SelectArguments,
    col: ColumnNumber,
) -> Option<ResolvedColumn> {
    let col_idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    match &select.columns {
        SelectedColumns::All => {
            let mut offset = col_idx;
            for (src_idx, source) in select.sources.iter().enumerate() {
                let src_cols = shape_columns(&steps[source.step]);
                if let Some(col_item) = src_cols.get(offset) {
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: ColumnNumber::from(u32::try_from(offset).unwrap_or(u32::MAX)),
                        kind: col_item.kind,
                    });
                }
                offset = offset.saturating_sub(src_cols.len());
            }
            None
        }
        SelectedColumns::Items(shared) => {
            let item = shared.as_ref().get(col_idx)?;
            let PlanExpression::Column(col_ref) = &item.value else {
                return None;
            };
            resolve_select_column(steps, select, col_ref)
        }
    }
}

/// Resolve an [`ExpressionColumn`] against `select.sources` and their admitted shapes.
fn resolve_select_column(
    steps: &Steps,
    select: &SelectArguments,
    col_ref: &ExpressionColumn,
) -> Option<ResolvedColumn> {
    let col_name = NameText::from(col_ref.column.as_ref());
    match &col_ref.alias {
        SourceAlias::Written(alias) => {
            for (src_idx, source) in select.sources.iter().enumerate() {
                if let SourceAlias::Written(src_alias) = &source.alias
                    && src_alias == alias
                {
                    let src_shape = &steps[source.step];
                    let col = find_column_index(src_shape, col_name)?;
                    let col_item = shape_column(src_shape, col)?;
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: col,
                        kind: col_item.kind,
                    });
                }
            }
            None
        }
        SourceAlias::Unwritten => {
            for (src_idx, source) in select.sources.iter().enumerate() {
                let src_shape = &steps[source.step];
                if let Some(col) = find_column_index(src_shape, col_name)
                    && let Some(col_item) = shape_column(src_shape, col)
                {
                    return Some(ResolvedColumn {
                        source: Count::from(src_idx),
                        column: col,
                        kind: col_item.kind,
                    });
                }
            }
            None
        }
    }
}

/// Report whether two shapes declare the exact same column names in order.
fn same_column_names(left: &Shape, right: &Shape) -> ShapeMatch {
    let left_cols = shape_columns(left);
    let right_cols = shape_columns(right);
    let identical = left_cols.len() == right_cols.len()
        && left_cols
            .iter()
            .zip(right_cols)
            .all(|(lhs, rhs)| lhs.name == rhs.name);
    if identical {
        ShapeMatch::Same
    } else {
        ShapeMatch::Different
    }
}

/// Find the column ordinal of `name` in `step_shape`.
fn find_column_index(step_shape: &Shape, name: NameText<'_>) -> Option<ColumnNumber> {
    shape_columns(step_shape)
        .iter()
        .position(|col| NameText::from(col.name.as_ref()) == name)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
}

/// Find the cell kind of `name` in `step_shape`.
fn find_column_kind(step_shape: &Shape, name: NameText<'_>) -> Option<CellKind> {
    shape_columns(step_shape)
        .iter()
        .find(|col| NameText::from(col.name.as_ref()) == name)
        .map(|col| col.kind)
}
