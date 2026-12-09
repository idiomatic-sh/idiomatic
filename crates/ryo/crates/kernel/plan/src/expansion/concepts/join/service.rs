//! Lowering of `join(...)` sugar calls into two-source `Select` steps.

use crate::expansion::concepts::arguments::service::constant_string_list;
use crate::expansion::concepts::filters::service::{aliased_col, fold_expressions, lower_constant};
use crate::expansion::concepts::relations::service::lower_relation_arg;
use crate::expansion::concepts::state::service::arg_key_ref;
use crate::expansion::concepts::state::service::push_step;
use crate::expansion::concepts::state::types::{
    AliasText, ArgKeyRef, ColumnText, OperatorSpelling, PackExpander, ProgramScope,
};
use crate::expansion::constants::{
    ARG_LEFT, ARG_LEFT_ON, ARG_OUTPUT, ARG_RIGHT, ARG_RIGHT_ON, JOIN_LEFT_ALIAS, JOIN_RIGHT_ALIAS,
};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PlanLoweringError, RuleContext, WrittenText};
use ryo_operators::{
    AliasName, Comparator, CountMark, OperatorCall, OperatorCatalog, OperatorName, PlanConstant,
    PlanExpression, ProbeMark, RowComparison, RowCondition, SelectArguments, SelectItem,
    SelectSource, SelectedColumns, SourceAlias, StepNumber,
};
use ryo_relations::Catalog;
use ryo_ryoql::syntax::service::argument_name_text;
use ryo_ryoql::{Argument, Attribution, QuerySpan};
use ryo_table::ColumnName;

/// Lower a `join(left=..., right=..., left-on=..., right-on=..., output=...)` call into a `Select`.
pub(crate) fn lower_join_call<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'_>,
    context: &RuleContext,
    arguments: &[Argument],
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let find_arg = |arg_name: ArgKeyRef<'_>| {
        arguments
            .iter()
            .rev()
            .find(|arg| arg_key_ref(argument_name_text(&arg.name)) == arg_name)
            .map(|arg| &arg.value)
            .ok_or_else(|| {
                ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
                    arg_name.0.to_owned(),
                )))
            })
    };
    let left = lower_relation_arg(
        expander,
        scope,
        context,
        find_arg(ArgKeyRef(ARG_LEFT))?,
        origin,
        span,
    )?;
    let right = lower_relation_arg(
        expander,
        scope,
        context,
        find_arg(ArgKeyRef(ARG_RIGHT))?,
        origin,
        span,
    )?;
    let left_on = lower_constant(find_arg(ArgKeyRef(ARG_LEFT_ON))?, &scope.parameters)
        .map_err(ExpandedFailure::Lowering)?;
    let right_on = lower_constant(find_arg(ArgKeyRef(ARG_RIGHT_ON))?, &scope.parameters)
        .map_err(ExpandedFailure::Lowering)?;
    let output = lower_constant(find_arg(ArgKeyRef(ARG_OUTPUT))?, &scope.parameters)
        .map_err(ExpandedFailure::Lowering)?;
    let join_word = OperatorSpelling(expander.operators.word(OperatorName::Join).into());
    let call = build_join_select(join_word, left, right, &left_on, &right_on, &output)
        .map_err(ExpandedFailure::Lowering)?;
    push_step(expander, call, None, None, origin, span)
}

/// Construct the two-source [`OperatorCall::Select`] corresponding to `join(...)`.
fn build_join_select(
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
    let condition = fold_expressions(
        left_keys.iter().zip(&right_keys).map(|(&l_col, &r_col)| {
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased_col(l_col, AliasText(JOIN_LEFT_ALIAS))),
                right: Box::new(aliased_col(r_col, AliasText(JOIN_RIGHT_ALIAS))),
            })
        }),
        PlanExpression::And,
    );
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
        condition: condition.map_or(RowCondition::Every, |term| {
            RowCondition::Tested(term.into())
        }),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    }))
}
