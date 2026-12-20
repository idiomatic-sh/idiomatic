//! Conjunct partitioning and two-step plan assembly for join reassociation.

use super::exprs::{all_expr_cols, fold_and, map_expr_cols};
use crate::lower::concepts::unfold::types::{BroadBaseInput, ReassocView, ViewSide};
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::{
    AliasName, Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

/// Canonical alias for the intermediate `T ⋈ Base_first` step in the second join.
const ALIAS_MID: &str = "$m";
/// Canonical alias for `Base_second` in the second join.
const ALIAS_SECOND: &str = "$s";

/// How the outer join connects the driver `T` to `first_side`.
pub(super) enum FirstChoice {
    /// Direct equijoin conjunct in `J` connects `T` to `first_side`.
    Direct {
        /// Side joined first.
        side: ViewSide,
    },
    /// Equijoin in `J` connects `T` to the opposite bridge column; rewrite via `V`'s equijoin bridge.
    Implied {
        /// Side joined first (the unique-key side of the bridge).
        side: ViewSide,
        /// Driver column equated to the bridge.
        driver_col: ColumnName,
        /// Bridge column on `side`.
        first_col: ColumnName,
        /// Index of the replaced conjunct in `J`'s conjunct list.
        replaced_conjunct: Count,
    },
}

/// Planned two-step rewrite replacing `J = T ⋈ V` with `T_1 = T ⋈ Base_first` and `J' = T_1 ⋈ Base_second`.
pub(super) struct ReassocPlan {
    /// New intermediate step `T_1 = T ⋈ Base_first`.
    pub mid_call: SelectArguments,
    /// Input steps for `T_1`.
    pub mid_inputs: Vec<StepNumber>,
    /// Output shape for `T_1`.
    pub mid_shape: Shape,
    /// Rewritten outer step `J' = T_1 ⋈ Base_second` (with placeholder `StepNumber(0)` for `T_1`).
    pub outer_call: SelectArguments,
    /// Native `Base_second` step.
    pub second_base_step: StepNumber,
}

/// Canonical source aliases assigned during a two-step join reassociation.
pub(super) struct ReassocAliases {
    /// Alias of the selective driver `T`.
    pub driver: SourceAlias,
    /// Alias of the base joined first (`$l` or `$r`).
    pub first: SourceAlias,
    /// Alias of the base joined second (`$r` or `$l`).
    pub second: SourceAlias,
}

/// Borrowed base inputs and shapes for one planned reassociation.
pub(super) struct ReassocBases<'a> {
    /// Driver step number.
    pub driver_step: StepNumber,
    /// Driver output shape.
    pub driver_shape: &'a Shape,
    /// First native base input.
    pub first_base: &'a BroadBaseInput,
    /// First base admitted shape.
    pub first_shape: &'a Shape,
    /// Second native base input.
    pub second_base: &'a BroadBaseInput,
}

/// Partitioned conjuncts assigned to Step 1 (`T ⋈ Base_first`) and Step 2 (`T_1 ⋈ Base_second`).
pub(super) struct SplitConjuncts {
    /// Conjuncts evaluated in `T ⋈ Base_first`.
    pub step1: Vec<PlanExpression>,
    /// Conjuncts evaluated in `T_1 ⋈ Base_second`.
    pub step2: Vec<PlanExpression>,
}

/// Reports whether `expr` mentions `target_alias`.
fn expr_mentions_alias(expr: &PlanExpression, target_alias: &SourceAlias) -> Presence {
    let absent = all_expr_cols(expr, &|col| {
        if col.alias == *target_alias {
            Presence::Absent
        } else {
            Presence::Present
        }
    });
    if absent == Presence::Absent {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Record all `(alias, column)` pairs from `expr` matching `alias_driver` or `alias_first` in order.
fn collect_needed_mid_cols(
    expr: &PlanExpression,
    alias_driver: &SourceAlias,
    alias_first: &SourceAlias,
    needed: &mut Vec<ExpressionColumn>,
) {
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col) => {
                if (col.alias == *alias_driver || col.alias == *alias_first)
                    && !needed.contains(col)
                {
                    needed.push(col.clone());
                }
            }
            PlanExpression::Not(inner) => stack.push(inner),
            PlanExpression::And(pair)
            | PlanExpression::Or(pair)
            | PlanExpression::In(pair)
            | PlanExpression::NotIn(pair) => {
                stack.push(&pair.right);
                stack.push(&pair.left);
            }
            PlanExpression::Compare(cmp) => {
                stack.push(&cmp.right);
                stack.push(&cmp.left);
            }
            PlanExpression::List(items) => {
                for item in items.iter().rev() {
                    stack.push(item);
                }
            }
            PlanExpression::Call(call) => {
                for arg in call.arguments.iter().rev() {
                    stack.push(arg);
                }
            }
            PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
        }
    }
}

/// Look up the [`CellKind`] of `col_name` in `shape`.
fn shape_cell_kind(shape: &Shape, col_name: &ColumnName) -> Option<CellKind> {
    shape
        .as_ref()
        .iter()
        .find(|field| field.name == *col_name)
        .map(|field| field.kind)
}

/// Partition outer, view, and extra base conjuncts into Step 1 and Step 2.
pub(super) fn split_reassoc_conjuncts(
    j_terms: Vec<PlanExpression>,
    view: &ReassocView,
    choice: &FirstChoice,
    aliases: &ReassocAliases,
    bases: &ReassocBases<'_>,
) -> SplitConjuncts {
    let mut step1 = Vec::new();
    let mut step2 = Vec::new();
    let replaced_idx = match choice {
        FirstChoice::Direct { .. } => None,
        FirstChoice::Implied {
            driver_col,
            first_col,
            replaced_conjunct,
            ..
        } => {
            step1.push(PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: driver_col.clone(),
                    alias: aliases.driver.clone(),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: first_col.clone(),
                    alias: aliases.first.clone(),
                })),
            }));
            Some(usize::from(*replaced_conjunct))
        }
    };
    for (idx, term) in j_terms.into_iter().enumerate() {
        if replaced_idx == Some(idx) {
            continue;
        }
        if expr_mentions_alias(&term, &aliases.second) == Presence::Present {
            step2.push(term);
        } else {
            step1.push(term);
        }
    }
    for term in &view.view_conjuncts {
        if expr_mentions_alias(term, &aliases.second) == Presence::Present {
            step2.push(term.clone());
        } else {
            step1.push(term.clone());
        }
    }
    if let RowCondition::Tested(extra) = &bases.first_base.extra_condition {
        step1.push(map_expr_cols(extra.as_ref(), &|col| ExpressionColumn {
            column: col.column.clone(),
            alias: aliases.first.clone(),
        }));
    }
    if let RowCondition::Tested(extra) = &bases.second_base.extra_condition {
        step2.push(map_expr_cols(extra.as_ref(), &|col| ExpressionColumn {
            column: col.column.clone(),
            alias: aliases.second.clone(),
        }));
    }
    SplitConjuncts { step1, step2 }
}

/// Build the intermediate `T_1` projection items, admitted shape, and column-name map.
fn build_mid_projection(
    bases: &ReassocBases<'_>,
    aliases: &ReassocAliases,
    needed_mid: Vec<ExpressionColumn>,
) -> Option<(
    Vec<SelectItem>,
    Shape,
    FxHashMap<ExpressionColumn, ColumnName>,
)> {
    let mut mid_items = Vec::with_capacity(needed_mid.len());
    let mut mid_shape_cols = Vec::with_capacity(needed_mid.len());
    let mut mid_col_lookup: FxHashMap<ExpressionColumn, ColumnName> = FxHashMap::default();
    for (pos, needed_col) in needed_mid.into_iter().enumerate() {
        let kind = if needed_col.alias == aliases.driver {
            shape_cell_kind(bases.driver_shape, &needed_col.column)?
        } else {
            shape_cell_kind(bases.first_shape, &needed_col.column)?
        };
        let out_name = ColumnName::from(format!("$c{pos}"));
        let _prev = mid_col_lookup.insert(needed_col.clone(), out_name.clone());
        mid_shape_cols.push(ShapeColumn {
            name: out_name.clone(),
            kind,
        });
        mid_items.push(SelectItem {
            name: out_name,
            value: PlanExpression::Column(needed_col),
        });
    }
    Some((mid_items, Shape::from(mid_shape_cols), mid_col_lookup))
}

/// Assemble the intermediate `T_1` and rewritten outer `J'` selects from split conjuncts.
pub(super) fn assemble_reassoc_plan(
    bases: &ReassocBases<'_>,
    aliases: ReassocAliases,
    split: SplitConjuncts,
    rewritten_items: Vec<SelectItem>,
) -> Option<ReassocPlan> {
    let mut needed_mid: Vec<ExpressionColumn> = Vec::new();
    for term in &split.step2 {
        collect_needed_mid_cols(term, &aliases.driver, &aliases.first, &mut needed_mid);
    }
    for item in &rewritten_items {
        collect_needed_mid_cols(
            &item.value,
            &aliases.driver,
            &aliases.first,
            &mut needed_mid,
        );
    }
    if needed_mid.is_empty() {
        return None;
    }

    let (mid_items, mid_shape, mid_col_lookup) = build_mid_projection(bases, &aliases, needed_mid)?;

    let mid_cond = fold_and(split.step1)?;
    let mid_call = SelectArguments {
        sources: vec![
            SelectSource {
                step: bases.driver_step,
                alias: aliases.driver,
            },
            SelectSource {
                step: bases.first_base.base_step,
                alias: aliases.first,
            },
        ],
        columns: SelectedColumns::Items(mid_items.into()),
        condition: RowCondition::Tested(mid_cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };

    let alias_mid = SourceAlias::Written(AliasName::from(ALIAS_MID.to_owned()));
    let alias_second = SourceAlias::Written(AliasName::from(ALIAS_SECOND.to_owned()));
    let rewrite_step2 = |col: &ExpressionColumn| -> ExpressionColumn {
        if let Some(mid_name) = mid_col_lookup.get(col) {
            ExpressionColumn {
                column: mid_name.clone(),
                alias: alias_mid.clone(),
            }
        } else if col.alias == aliases.second {
            ExpressionColumn {
                column: col.column.clone(),
                alias: alias_second.clone(),
            }
        } else {
            col.clone()
        }
    };
    let final_step2_terms: Vec<PlanExpression> = split
        .step2
        .iter()
        .map(|term| map_expr_cols(term, &rewrite_step2))
        .collect();
    let outer_cond = fold_and(final_step2_terms)?;
    let outer_items: Vec<SelectItem> = rewritten_items
        .into_iter()
        .map(|item| SelectItem {
            name: item.name,
            value: map_expr_cols(&item.value, &rewrite_step2),
        })
        .collect();
    let outer_call = SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: alias_mid,
            },
            SelectSource {
                step: bases.second_base.base_step,
                alias: alias_second,
            },
        ],
        columns: SelectedColumns::Items(outer_items.into()),
        condition: RowCondition::Tested(outer_cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };

    Some(ReassocPlan {
        mid_call,
        mid_inputs: vec![bases.driver_step, bases.first_base.base_step],
        mid_shape,
        outer_call,
        second_base_step: bases.second_base.base_step,
    })
}
