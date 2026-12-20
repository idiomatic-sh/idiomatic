//! Scalar expressions, filters, projections, and constant argument lowering.
use super::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::types::{ProgramScope, ProjectedSourceColumn, StepBinding};
use crate::expansion::constants::POINT_LOWER_SELECT_CONDITION;
use crate::expansion::constants::{MISSING_ALTERNATIVE, MISSING_NEGATED_CONDITION, TRUTH_WORDS};
use crate::expansion::types::Steps;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::SchemaResolution;
use hashbrown::HashMap;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ConstantEntryKey;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::ColumnReference;
use ryo_ryoql::query_syntax::types::Columns;
use ryo_ryoql::query_syntax::types::Condition;
use ryo_ryoql::query_syntax::types::Filter;
use ryo_ryoql::query_syntax::types::Joining;
use ryo_ryoql::query_syntax::types::Renaming;
use ryo_ryoql::query_syntax::types::Select;
use ryo_ryoql::query_syntax::types::SelectedValue;
use ryo_ryoql::query_syntax::types::WrittenApplied;
use ryo_ryoql::query_syntax::types::WrittenFunction;
use ryo_ryoql::query_syntax::types::WrittenOperand;
use ryo_ryoql::query_syntax::types::WrittenTest;
use ryo_tree::tree_read::types::Presence;

/// Lower join keys and scalar filters into a single row condition.
#[derive(Debug, Clone)]
pub(super) struct SelectConditionsService<I> {
    /// Shared with the expansion service.
    instruments: I,
}

impl<I: Instruments> SelectConditionsService<I> {
    /// Bind this operation to the selected instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Borrow the input identity without copying its names.
fn projected_column(reference: &ColumnReference) -> ProjectedSourceColumn<'_> {
    ProjectedSourceColumn {
        alias: &reference.alias,
        column: &reference.column,
    }
}

/// Boolean operator connecting expressions in written order.
#[derive(Clone, Copy)]
enum Junction {
    /// Every condition must hold.
    All,
    /// Any alternative may hold.
    Any,
}
/// Fold a slice of expressions left-to-right using `combine`.
fn fold_expressions(
    expressions: impl IntoIterator<Item = PlanExpression>,
    combine: Junction,
) -> Option<PlanExpression> {
    expressions.into_iter().reduce(|left, right| {
        let pair = ExpressionPair {
            left: Box::new(left),
            right: Box::new(right),
        };
        match combine {
            Junction::All => PlanExpression::And(pair),
            Junction::Any => PlanExpression::Or(pair),
        }
    })
}

/// Lower a list of `where` conditions into a left-to-right conjunction.
fn lower_conjunction(
    conditions: &[Condition],
    parameters: &HashMap<ParameterName, PlanConstant>,
) -> Result<Option<PlanExpression>, PlanLoweringError> {
    let mut lowered = Vec::with_capacity(conditions.len());
    for condition in conditions {
        let expr = match condition {
            Condition::Test(filter) => lower_filter(filter, parameters)?,
            Condition::Not(negated) => lower_conjunction(negated, parameters)?
                .map(|inner| PlanExpression::Not(Box::new(inner)))
                .ok_or_else(|| {
                    PlanLoweringError::NotGiven(WrittenText::from(
                        MISSING_NEGATED_CONDITION.to_owned(),
                    ))
                })?,
            Condition::Any(alternatives) => {
                let mut branches = Vec::with_capacity(alternatives.len());
                for branch in alternatives {
                    if let Some(expr) = lower_conjunction(branch, parameters)? {
                        branches.push(expr);
                    }
                }
                fold_expressions(branches, Junction::Any).ok_or_else(|| {
                    PlanLoweringError::NotGiven(WrittenText::from(MISSING_ALTERNATIVE.to_owned()))
                })?
            }
        };
        lowered.push(expr);
    }
    Ok(fold_expressions(lowered, Junction::All))
}

/// Lower one filter test into a [`PlanExpression`].
fn lower_filter(
    filter: &Filter,
    parameters: &HashMap<ParameterName, PlanConstant>,
) -> Result<PlanExpression, PlanLoweringError> {
    let left = lower_operand(&filter.left, parameters)?;
    let right = lower_operand(&filter.right, parameters)?;
    let cmp = |comparator| {
        PlanExpression::Compare(RowComparison {
            comparator,
            left: Box::new(left.clone()),
            right: Box::new(right.clone()),
        })
    };
    let pair = |lhs, rhs| ExpressionPair {
        left: Box::new(lhs),
        right: Box::new(rhs),
    };
    let func = |function, lhs, rhs| {
        PlanExpression::Call(FunctionCall {
            function,
            arguments: vec![lhs, rhs],
        })
    };
    Ok(match filter.test {
        WrittenTest::Equal => cmp(Comparator::Equal),
        WrittenTest::NotEqual => cmp(Comparator::NotEqual),
        WrittenTest::LessThan => cmp(Comparator::Less),
        WrittenTest::LessThanOrEqual => cmp(Comparator::LessOrEqual),
        WrittenTest::GreaterThan => cmp(Comparator::Greater),
        WrittenTest::GreaterThanOrEqual => cmp(Comparator::GreaterOrEqual),
        WrittenTest::In => PlanExpression::In(pair(left, right)),
        WrittenTest::NotIn => PlanExpression::NotIn(pair(left, right)),
        WrittenTest::GlobAny => func(Function::GlobAny, left, right),
        WrittenTest::NotGlobAny => {
            PlanExpression::Not(Box::new(func(Function::GlobAny, left, right)))
        }
        WrittenTest::FloatTextGreaterThanOrEqual => {
            func(Function::FloatTextGreaterOrEqual, left, right)
        }
        WrittenTest::StartsWith => func(Function::StartsWith, left, right),
        WrittenTest::EndsWith => func(Function::EndsWith, left, right),
        WrittenTest::Matches => func(Function::Matches, left, right),
        WrittenTest::NumericGreaterThanOrEqual => {
            func(Function::NumericGreaterOrEqual, left, right)
        }
        WrittenTest::IntegerSuccessor => func(Function::IntegerSuccessor, left, right),
        WrittenTest::NaturalLessThan => func(Function::NaturalLess, left, right),
    })
}

/// Lower one filter operand (`true`/`false` bare columns become literal text constants).
fn lower_operand(
    written: &WrittenOperand,
    parameters: &HashMap<ParameterName, PlanConstant>,
) -> Result<PlanExpression, PlanLoweringError> {
    match written {
        WrittenOperand::Column(reference) => {
            if reference.alias == SourceAlias::Unwritten
                && TRUTH_WORDS.contains(&reference.column.as_ref())
            {
                Ok(PlanExpression::Literal(PlanConstant::Text(
                    LiteralText::from(reference.column.as_ref().to_owned()),
                )))
            } else {
                Ok(lower_column_ref(reference))
            }
        }
        WrittenOperand::Parameter(name) => {
            let value = lookup_param(&ParameterName::from(name.as_ref().to_owned()), parameters)?;
            Ok(constant_to_expr(value))
        }
        WrittenOperand::Text(text) => {
            let literal: &str = text.as_ref();
            Ok(PlanExpression::Literal(PlanConstant::Text(
                LiteralText::from(literal.to_owned()),
            )))
        }
        WrittenOperand::Number(number) => Ok(PlanExpression::Number(PlanNumber::Whole(
            WholeNumber::from(i64::from(*number)),
        ))),
        WrittenOperand::Function(applied) => lower_applied(applied, parameters),
    }
}

/// Lower a scalar function application (`concat`, `pascal`, `camel`, `snake`, `kebab`, `lower`).
fn lower_applied(
    applied: &WrittenApplied,
    parameters: &HashMap<ParameterName, PlanConstant>,
) -> Result<PlanExpression, PlanLoweringError> {
    let function = match applied.function {
        WrittenFunction::Concat => Function::Concat,
        WrittenFunction::Pascal => Function::Pascal,
        WrittenFunction::Camel => Function::Camel,
        WrittenFunction::Snake => Function::Snake,
        WrittenFunction::Kebab => Function::Kebab,
        WrittenFunction::Lower => Function::Lower,
    };
    let mut arguments = Vec::with_capacity(applied.arguments.len());
    for arg in &applied.arguments {
        arguments.push(lower_operand(arg, parameters)?);
    }
    Ok(PlanExpression::Call(FunctionCall {
        function,
        arguments,
    }))
}

/// Convert a bound [`PlanConstant`] into its equivalent [`PlanExpression`].
fn constant_to_expr(value: PlanConstant) -> PlanExpression {
    match value {
        PlanConstant::Number(number) => PlanExpression::Number(number),
        PlanConstant::List(items) => {
            PlanExpression::List(items.into_iter().map(constant_to_expr).collect())
        }
        PlanConstant::Text(_) | PlanConstant::Map(_) | PlanConstant::Absent => {
            PlanExpression::Literal(value)
        }
    }
}

/// Lower a [`ColumnReference`] into a [`PlanExpression::Column`].
fn lower_column_ref(reference: &ColumnReference) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        column: reference.column.clone(),
        alias: reference.alias.clone(),
    })
}

/// Look up a bound parameter value by name.
fn lookup_param(
    name: &ParameterName,
    parameters: &HashMap<ParameterName, PlanConstant>,
) -> Result<PlanConstant, PlanLoweringError> {
    parameters.get(name).cloned().ok_or_else(|| {
        PlanLoweringError::UnknownParameter(WrittenText::from(name.as_ref().to_owned()))
    })
}

impl<I: Instruments> SelectConditionsServicePort for SelectConditionsService<I> {
    fn has_unprojected_filter(&self, select: &Select) -> Presence {
        if !matches!(select.join, Joining::Joined(_)) || select.filters.is_empty() {
            return Presence::Absent;
        }
        let Columns::Listed(listed) = &select.columns else {
            return Presence::Absent;
        };
        let projected: FxHashSet<ProjectedSourceColumn<'_>> = listed
            .iter()
            .filter_map(|item| match &item.column {
                SelectedValue::Column(reference) => Some(projected_column(reference)),
                SelectedValue::Applied(_) | SelectedValue::Constant(_) => None,
            })
            .collect();
        conditions_read_unprojected(&select.filters, &projected)
    }

    fn arg_has_hidden_filter(&self, scope: &ProgramScope<'_>, value: &ArgumentValue) -> Presence {
        let binding = match value {
            ArgumentValue::Word(word) => StepBinding(word.as_ref()),
            ArgumentValue::Step(name) => StepBinding(name.0.as_ref()),
            ArgumentValue::Text(_)
            | ArgumentValue::Number(_)
            | ArgumentValue::Parameter(_)
            | ArgumentValue::List(_)
            | ArgumentValue::Map(_) => return Presence::Absent,
        };
        if scope.hidden_filter_steps.contains(&binding) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    fn ordered_projection(
        &self,
        scope: &ProgramScope<'_>,
        value: &ArgumentValue,
        steps: &Steps,
        from: StepNumber,
    ) -> SchemaResolution<ProjectArguments> {
        if self.arg_has_hidden_filter(scope, value) == Presence::Absent {
            return SchemaResolution::Unresolved;
        }
        // Keep every projected column so distinct tuples with the same key and order still collide.
        SchemaResolution::Resolved(ProjectArguments {
            from,
            columns: steps[from]
                .as_ref()
                .iter()
                .map(|column| column.name.clone())
                .collect(),
        })
    }

    fn lower_selected_columns(
        &self,
        columns: &Columns,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<SelectedColumns, PlanLoweringError> {
        match columns {
            Columns::Every => Ok(SelectedColumns::All),
            Columns::Listed(listed) => {
                let mut items = Vec::with_capacity(listed.len());
                for item in listed {
                    let select_item = match (&item.column, &item.rename) {
                        (SelectedValue::Column(reference), Renaming::Unchanged) => SelectItem {
                            name: reference.column.clone(),
                            value: lower_column_ref(reference),
                        },
                        (SelectedValue::Column(reference), Renaming::Renamed(name)) => SelectItem {
                            name: name.clone(),
                            value: lower_column_ref(reference),
                        },
                        (SelectedValue::Applied(applied), Renaming::Renamed(name)) => SelectItem {
                            name: name.clone(),
                            value: lower_applied(applied, parameters)?,
                        },
                        (SelectedValue::Constant(constant), Renaming::Renamed(name)) => {
                            SelectItem {
                                name: name.clone(),
                                value: lower_operand(constant, parameters)?,
                            }
                        }
                        (
                            SelectedValue::Applied(_) | SelectedValue::Constant(_),
                            Renaming::Unchanged,
                        ) => {
                            return Err(PlanLoweringError::UnnamedColumn);
                        }
                    };
                    items.push(select_item);
                }
                Ok(SelectedColumns::Items(items.into()))
            }
        }
    }
    fn lower_constant(
        &self,
        value: &ArgumentValue,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<PlanConstant, PlanLoweringError> {
        match value {
            ArgumentValue::Text(text) => {
                let literal: &str = text.as_ref();
                Ok(PlanConstant::Text(LiteralText::from(literal.to_owned())))
            }
            ArgumentValue::Number(number) => Ok(PlanConstant::Number(PlanNumber::Whole(
                WholeNumber::from(i64::from(*number)),
            ))),
            ArgumentValue::Word(word) => {
                let text: &str = word.as_ref();
                Ok(PlanConstant::Text(LiteralText::from(text.to_owned())))
            }
            ArgumentValue::Step(step) => {
                let text: &str = step.0.as_ref();
                Ok(PlanConstant::Text(LiteralText::from(text.to_owned())))
            }
            ArgumentValue::Parameter(name) => {
                lookup_param(&ParameterName::from(name.as_ref().to_owned()), parameters)
            }
            ArgumentValue::List(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.lower_constant(item, parameters)?);
                }
                Ok(PlanConstant::List(values))
            }
            ArgumentValue::Map(arguments) => {
                let mut entries: Vec<ConstantEntry> = Vec::new();
                for arg in arguments {
                    let key_text: &str = arg.name.as_ref();
                    let key = ConstantEntryKey::from(key_text.to_owned());
                    let val = self.lower_constant(&arg.value, parameters)?;
                    if let Some(existing) = entries.iter_mut().find(|entry| entry.key == key) {
                        existing.value = val;
                    } else {
                        entries.push(ConstantEntry { key, value: val });
                    }
                }
                Ok(PlanConstant::Map(entries))
            }
        }
    }

    fn all_conditions(&self, predicates: impl Iterator<Item = PlanExpression>) -> RowCondition {
        match fold_expressions(predicates, Junction::All) {
            None => RowCondition::Every,
            Some(cond) => RowCondition::Tested(cond.into()),
        }
    }

    fn lower_select_condition(
        &self,
        select: &Select,
        parameters: &HashMap<ParameterName, PlanConstant>,
    ) -> Result<RowCondition, PlanLoweringError> {
        // Retain the clock recorded with existing captures across the source move.
        let point = POINT_LOWER_SELECT_CONDITION.into();
        self.instruments.measure(point, || {
            let keys = match &select.join {
                Joining::Alone => None,
                Joining::Joined(join) => fold_expressions(
                    join.on.iter().map(|key| {
                        PlanExpression::Compare(RowComparison {
                            comparator: Comparator::Equal,
                            left: Box::new(lower_column_ref(&key.left)),
                            right: Box::new(lower_column_ref(&key.right)),
                        })
                    }),
                    Junction::All,
                ),
            };
            let filters = lower_conjunction(&select.filters, parameters)?;
            Ok(self.all_conditions(keys.into_iter().chain(filters)))
        })
    }
}

/// Report whether any written `where` condition reads a column absent from `projected`.
fn conditions_read_unprojected(
    conditions: &[Condition],
    projected: &FxHashSet<ProjectedSourceColumn<'_>>,
) -> Presence {
    if conditions.iter().any(|condition| match condition {
        Condition::Test(filter) => {
            operand_reads_unprojected(&filter.left, projected) == Presence::Present
                || operand_reads_unprojected(&filter.right, projected) == Presence::Present
        }
        Condition::Not(inner) => conditions_read_unprojected(inner, projected) == Presence::Present,
        Condition::Any(branches) => branches
            .iter()
            .any(|branch| conditions_read_unprojected(branch, projected) == Presence::Present),
    }) {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Report whether a written filter operand references any column absent from `projected`.
fn operand_reads_unprojected(
    operand: &WrittenOperand,
    projected: &FxHashSet<ProjectedSourceColumn<'_>>,
) -> Presence {
    match operand {
        WrittenOperand::Column(reference) => {
            let is_truth_literal = reference.alias == SourceAlias::Unwritten
                && TRUTH_WORDS.contains(&reference.column.as_ref());
            if is_truth_literal || projected.contains(&projected_column(reference)) {
                Presence::Absent
            } else {
                Presence::Present
            }
        }
        WrittenOperand::Function(applied) => {
            if applied
                .arguments
                .iter()
                .any(|arg| operand_reads_unprojected(arg, projected) == Presence::Present)
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        WrittenOperand::Parameter(_) | WrittenOperand::Text(_) | WrittenOperand::Number(_) => {
            Presence::Absent
        }
    }
}
