//! Pure construction of two-source `Select` calls from `join(...)` sugar arguments.
use super::interface::JoinServicePort;
use crate::arguments::constants::{ARG_LEFT, ARG_LEFT_ON, ARG_OUTPUT, ARG_RIGHT, ARG_RIGHT_ON};
use crate::arguments::types::{ArgKeyRef, OperatorSpelling};
use crate::expansion::concepts::fragment_statements::interface::FragmentStatementsServicePort;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::types::{AliasText, ColumnText, ProgramScope};
use crate::expansion::constants::{JOIN_LEFT_ALIAS, JOIN_RIGHT_ALIAS};
use crate::expansion::types::ExpandedFailure;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use instrumentation::Instruments;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_table::table::types::ColumnName;

/// Translate named join arguments into two-source select expressions.
#[derive(Debug)]
pub(super) struct JoinService<I, C, F> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolve constants with the same parameter policy as selects.
    conditions: C,
    /// Resolve the required named arguments with the expansion policy.
    fragments: F,
}

impl<I: Instruments, C: SelectConditionsServicePort, F: FragmentStatementsServicePort>
    JoinService<I, C, F>
{
    /// Bind this operation to the selected instruments.
    pub(super) const fn new(instruments: I, conditions: C, fragments: F) -> Self {
        Self {
            instruments,
            conditions,
            fragments,
        }
    }

    /// Construct the two-source [`OperatorCall::Select`] corresponding to `join(...)`.
    fn build_join_select(
        &self,
        join_word: OperatorSpelling<'_>,
        left: StepNumber,
        right: StepNumber,
        left_on: &PlanConstant,
        right_on: &PlanConstant,
        output: &PlanConstant,
    ) -> Result<OperatorCall, PlanLoweringError> {
        let join_err = |arg: ArgKeyRef<'_>| PlanLoweringError::OperatorArgument {
            operator: WrittenText::from(join_word.0.to_owned()),
            argument: WrittenText::from(arg.0.to_owned()),
        };
        let left_keys =
            constant_string_list(left_on).ok_or_else(|| join_err(ArgKeyRef(ARG_LEFT_ON)))?;
        let right_keys =
            constant_string_list(right_on).ok_or_else(|| join_err(ArgKeyRef(ARG_RIGHT_ON)))?;
        if left_keys.len() != right_keys.len() {
            return Err(join_err(ArgKeyRef(ARG_RIGHT_ON)));
        }
        let predicates = left_keys.iter().zip(&right_keys).map(|(&l_col, &r_col)| {
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased_col(l_col, AliasText(JOIN_LEFT_ALIAS))),
                right: Box::new(aliased_col(r_col, AliasText(JOIN_RIGHT_ALIAS))),
            })
        });
        let condition = self.conditions.all_conditions(predicates);
        let PlanConstant::Map(entries) = output else {
            return Err(join_err(ArgKeyRef(ARG_OUTPUT)));
        };
        let mut items = Vec::with_capacity(entries.len());
        for entry in entries {
            let PlanConstant::List(pair) = &entry.value else {
                return Err(join_err(ArgKeyRef(ARG_OUTPUT)));
            };
            let [PlanConstant::Text(side), PlanConstant::Text(col)] = pair.as_slice() else {
                return Err(join_err(ArgKeyRef(ARG_OUTPUT)));
            };
            let alias = match side.as_ref() {
                ARG_LEFT => AliasText(JOIN_LEFT_ALIAS),
                ARG_RIGHT => AliasText(JOIN_RIGHT_ALIAS),
                _ => return Err(join_err(ArgKeyRef(ARG_OUTPUT))),
            };
            items.push(SelectItem {
                name: ColumnName::from(entry.key.as_ref().to_owned()),
                value: aliased_col(ColumnText(col.as_ref()), alias),
            });
        }
        Ok(OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    step: left,
                    alias: SourceAlias::Written(AliasName::from(JOIN_LEFT_ALIAS.to_owned())),
                },
                SelectSource {
                    step: right,
                    alias: SourceAlias::Written(AliasName::from(JOIN_RIGHT_ALIAS.to_owned())),
                },
            ],
            columns: SelectedColumns::Items(items.into()),
            condition,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }))
    }
}

/// Extract a borrowed list of column text strings from a constant.
fn constant_string_list(constant: &PlanConstant) -> Option<Vec<ColumnText<'_>>> {
    let PlanConstant::List(items) = constant else {
        return None;
    };
    items
        .iter()
        .map(|item| match item {
            PlanConstant::Text(text) => Some(ColumnText(text.as_ref())),
            PlanConstant::Number(_)
            | PlanConstant::List(_)
            | PlanConstant::Map(_)
            | PlanConstant::Absent => None,
        })
        .collect()
}

impl<I: Instruments, C: SelectConditionsServicePort, F: FragmentStatementsServicePort>
    JoinServicePort for JoinService<I, C, F>
{
    fn lower_join_select(
        &self,
        join_word: OperatorSpelling<'_>,
        left: StepNumber,
        right: StepNumber,
        arguments: &[Argument],
        scope: &ProgramScope<'_>,
    ) -> Result<OperatorCall, ExpandedFailure> {
        let point = concat!(module_path!(), stringify!(::lower_join_select)).into();
        self.instruments.measure(point, || {
            let left_on = self
                .conditions
                .lower_constant(
                    self.fragments
                        .require_named_arg(arguments, ArgKeyRef(ARG_LEFT_ON))?,
                    &scope.parameters,
                )
                .map_err(ExpandedFailure::Lowering)?;
            let right_on = self
                .conditions
                .lower_constant(
                    self.fragments
                        .require_named_arg(arguments, ArgKeyRef(ARG_RIGHT_ON))?,
                    &scope.parameters,
                )
                .map_err(ExpandedFailure::Lowering)?;
            let output = self
                .conditions
                .lower_constant(
                    self.fragments
                        .require_named_arg(arguments, ArgKeyRef(ARG_OUTPUT))?,
                    &scope.parameters,
                )
                .map_err(ExpandedFailure::Lowering)?;
            self.build_join_select(join_word, left, right, &left_on, &right_on, &output)
                .map_err(ExpandedFailure::Lowering)
        })
    }
}

/// Construct an aliased column expression for `join` lowering.
fn aliased_col(column: ColumnText<'_>, alias: AliasText<'_>) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        column: ColumnName::from(column.0.to_owned()),
        alias: SourceAlias::Written(AliasName::from(alias.0.to_owned())),
    })
}
