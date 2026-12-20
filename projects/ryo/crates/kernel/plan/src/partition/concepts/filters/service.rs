//! Crossing column projection and literal-key filter extraction across cross-file readers.

use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::concepts::columns::types::ResolvedColumn;
use ryo_table::table::types::TableOrdinal;

use super::interface::FiltersServicePort;
use super::types::CrossingProjection;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;

use crate::partition::constants::{CHILD_COLUMN, PARENT_COLUMN};
use crate::partition::types::{CrossingKey, KeyBytes};
use instrumentation::Instruments;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use std::collections::BTreeSet;

/// Whether a crossing source column is inspected by any cross-file reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColumnUsage {
    /// Column is read across the cut.
    Used,
    /// Column is not needed across the cut.
    Unused,
}

/// Whether all named columns for a reader were resolved in the source shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReaderColumns {
    /// Every referenced column was marked selectively.
    Resolved,
    /// Reader requires every column of the source.
    RequiresAll,
}

/// Ordered key entry used to deduplicate crossing literal equalities.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct OrderedKey {
    /// Column tested.
    column: ColumnNumber,
    /// Key bytes.
    text: KeyBytes,
}

/// Identify the rows and columns needed after a file boundary.
#[derive(Debug)]
pub(super) struct FiltersService<I, ColumnsOps> {
    /// Selected columns operations.
    columns: ColumnsOps,

    /// Inherited from the rule cut owner.
    instruments: I,
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> FiltersService<I, ColumnsOps> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(columns: ColumnsOps, instruments: I) -> Self {
        Self {
            columns,
            instruments,
        }
    }
    /// Collect the normalized set of columns cross-file readers inspect on `source`.
    fn crossing_columns(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        source: StepNumber,
        cross_readers: &[StepNumber],
    ) -> ColumnSet {
        let source_shape = &steps[source];
        let mut used = vec![ColumnUsage::Unused; self.columns.shape_columns(source_shape).len()];
        if matches!(&steps[rule], RuleEmit::Written(written) if written.step == source) {
            used.fill(ColumnUsage::Used);
        }
        for &reader in cross_readers {
            if self.mark_reader_columns(steps, source, source_shape, reader, &mut used)
                == ReaderColumns::RequiresAll
            {
                used.fill(ColumnUsage::Used);
                break;
            }
        }
        let cols: Vec<ColumnNumber> = used
            .into_iter()
            .enumerate()
            .filter_map(|(idx, usage)| {
                (usage == ColumnUsage::Used)
                    .then_some(ColumnNumber::from(TableOrdinal::from_index(idx).0))
            })
            .collect();
        ColumnSet(cols.into_boxed_slice())
    }
    /// Mark columns of `source` read by one cross-file reader step.
    fn mark_reader_columns(
        &self,
        steps: &Steps,
        source: StepNumber,
        source_shape: &Shape,
        reader: StepNumber,
        used: &mut [ColumnUsage],
    ) -> ReaderColumns {
        let Some(call) = steps[..].get(usize::from(reader)) else {
            return ReaderColumns::RequiresAll;
        };
        if let OperatorCall::Select(select) = call {
            self.mark_select_source_columns(steps, select, source, used);
            ReaderColumns::Resolved
        } else if let OperatorCall::Axis(axis) = call
            && axis.relation == source
            && axis.from != source
            && axis.domain != source
        {
            self.mark_named_columns(source_shape, &[PARENT_COLUMN, CHILD_COLUMN], used)
        } else if let OperatorCall::Antijoin(anti) = call
            && anti.right == source
            && anti.left != source
        {
            let names: Vec<NameText<'_>> = anti
                .right_on
                .iter()
                .map(|name| NameText::from(name.as_ref()))
                .collect();
            self.mark_named_columns(source_shape, &names, used)
        } else {
            ReaderColumns::RequiresAll
        }
    }
    /// Mark every named column in `source_shape`, failing to `RequiresAll` if any is absent.
    fn mark_named_columns(
        &self,
        source_shape: &Shape,
        names: &[NameText<'_>],
        used: &mut [ColumnUsage],
    ) -> ReaderColumns {
        for &name in names {
            let Some(col) =
                Option::<ColumnNumber>::from(self.columns.find_column_index(source_shape, name))
            else {
                return ReaderColumns::RequiresAll;
            };
            mark_column(used, col);
        }
        ReaderColumns::Resolved
    }
    /// Mark every column of `source` read by `select`'s condition and projection items.
    fn mark_select_source_columns(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        source: StepNumber,
        used: &mut [ColumnUsage],
    ) {
        for (alias, src) in select.sources.iter().enumerate() {
            if src.step != source {
                continue;
            }
            let target = Count::from(alias);
            if let RowCondition::Tested(cond) = &select.condition {
                self.mark_expr_columns(steps, select, cond.as_ref(), target, used);
            }
            match &select.columns {
                SelectedColumns::All => used.fill(ColumnUsage::Used),
                SelectedColumns::Items(shared) => {
                    for item in shared.as_ref() {
                        self.mark_expr_columns(steps, select, &item.value, target, used);
                    }
                }
            }
        }
    }
    /// Mark every column referenced by `expr` belonging to source slot `target`.
    fn mark_expr_columns(
        &self,
        steps: &Steps,
        select: &SelectArguments,
        expr: &PlanExpression,
        target: Count,
        used: &mut [ColumnUsage],
    ) {
        let mut stack = vec![expr];
        while let Some(node) = stack.pop() {
            match node {
                PlanExpression::Column(col_ref) => {
                    if let Some(resolved) = Option::<ResolvedColumn>::from(
                        self.columns.resolve_select_column(steps, select, col_ref),
                    ) && resolved.source == target
                    {
                        mark_column(used, resolved.column);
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
    }
    /// Collect literal symbol equality filters shared across every cross-file reader of `source`.
    fn crossing_keys(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        source: StepNumber,
        cross_readers: &[StepNumber],
    ) -> Vec<CrossingKey> {
        if matches!(
            steps[..].get(usize::from(source)),
            Some(OperatorCall::Base(_))
        ) || matches!(&steps[rule], RuleEmit::Written(written) if written.step == source)
        {
            return Vec::new();
        }
        let mut alternatives = BTreeSet::new();
        for &reader in cross_readers {
            let Some(OperatorCall::Select(select)) = steps[..].get(usize::from(reader)) else {
                return Vec::new();
            };
            let terms = self.columns.flattened_condition(&select.condition);
            for (alias, src) in select.sources.iter().enumerate() {
                if src.step != source {
                    continue;
                }
                let target = Count::from(alias);
                let found = terms.0.iter().find_map(|term| {
                    Option::<CrossingKey>::from(
                        self.columns
                            .symbol_literal_equality(steps, select, term, target),
                    )
                });
                match found {
                    Some(key) => {
                        let _inserted = alternatives.insert(OrderedKey {
                            column: key.column,
                            text: key.text,
                        });
                    }
                    None => return Vec::new(),
                }
            }
        }
        alternatives
            .into_iter()
            .map(|entry| CrossingKey {
                column: entry.column,
                text: entry.text,
            })
            .collect()
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> FiltersServicePort
    for FiltersService<I, ColumnsOps>
{
    /// Inspect the same set of cross-file consumers for projection and literal filters.
    fn project_crossing(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        source: StepNumber,
        readers: &[StepNumber],
    ) -> CrossingProjection {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::project_crossing)).into(),
            || CrossingProjection {
                columns: self.crossing_columns(steps, rule, source, readers),
                keys: self.crossing_keys(steps, rule, source, readers),
            },
        )
    }
}

/// Mark one column slot as used if in bounds.
fn mark_column(used: &mut [ColumnUsage], col: ColumnNumber) {
    let idx = usize::try_from(u32::from(col)).unwrap_or(usize::MAX);
    if let Some(slot) = used.get_mut(idx) {
        *slot = ColumnUsage::Used;
    }
}
