//! Row-free facts exposed to the screen by a prepared relational operation.
use crate::compare::types::{Function, PlanConstant, PlanExpression};
use crate::operator_catalog::concepts::arguments::types::Side;
use crate::operator_catalog::concepts::arguments::types::{EdgeKeys, OptionalColumn};
use crate::operator_catalog::concepts::arguments::types::{RowCondition, SelectedColumns};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{
    ColumnOrigin, Gate, InputNumber, InputSet, RowFailure, StepScope, StepSummary,
};

/// Convert a prepared node identifier to its offset in worker and plan storage.
pub(crate) fn plan_index(
    node: crate::prepare::concepts::steps::types::PlanNodeId,
) -> crate::prepare::concepts::steps::types::NodeAddress {
    crate::prepare::concepts::steps::types::NodeAddress(
        usize::try_from(u32::from(node)).unwrap_or(usize::MAX),
    )
}

use crate::prepare::concepts::predicates::schema::{SourceColumn, read_column, source};

use ryo_symbols::Intern;
use ryo_table::{CellKind, ColumnName, Shape, table::service::columns};

/// A bad pattern can first be discovered while reading a row.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PatternBinding {
    /// Static text is compiled during preparation.
    Literal,
    /// A row supplies the text to be compiled.
    PerRow,
}

/// Require the sole producer at the supplied logical position.
fn only(input: InputNumber) -> InputSet {
    InputSet(vec![input].into())
}
/// Return all input positions, in plan order.
fn all(inputs: &[&Shape]) -> InputSet {
    InputSet((0..inputs.len()).map(InputNumber::from).collect())
}
/// Determine which empty inputs prove the output is empty.
fn gate(call: &OperatorCall, inputs: &[&Shape]) -> Gate {
    use OperatorCall as Call;
    match call {
        Call::Rows(_) => Gate::Always,
        Call::Union(_) => Gate::AnyOf(all(inputs)),
        Call::Difference(args) => Gate::AllOf(InputSet(
            args.written_inputs
                .0
                .iter()
                .position(|step| *step == args.left)
                .into_iter()
                .map(InputNumber::from)
                .collect(),
        )),
        Call::Worklist(args) => Gate::AllOf(InputSet(
            args.written_inputs
                .0
                .iter()
                .position(|step| *step == args.from)
                .into_iter()
                .map(InputNumber::from)
                .collect(),
        )),
        Call::Select(_) | Call::OrderedMatch(_) | Call::Intersection(_) | Call::AsOf(_) => {
            Gate::AllOf(all(inputs))
        }
        Call::Antijoin(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Capture(_)
        | Call::Closure(_)
        | Call::Cycles(_)
        | Call::Extend(_)
        | Call::FitsRendered(_)
        | Call::Follow(_)
        | Call::GroupCount(_)
        | Call::GroupDigest(_)
        | Call::GroupMax(_)
        | Call::GroupMin(_)
        | Call::GroupOrdinal(_)
        | Call::Order(_)
        | Call::OrderedDfs(_)
        | Call::Prefixes(_)
        | Call::Project(_)
        | Call::Rank(_)
        | Call::RenderSyntax(_)
        | Call::Replace(_)
        | Call::SourceMatches(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_)
        | Call::SubtreeClass(_)
        | Call::Words(_) => Gate::AllOf(only(0.into())),
    }
}

/// Resolve a named result column of a two-sided ordered operation.
fn side_origin(
    inputs: &[&Shape],
    field: &crate::operator_catalog::concepts::arguments::types::OutputColumn,
) -> Option<SourceColumn> {
    let input = match field.side {
        Side::Left => InputNumber::from(0),
        Side::Right => InputNumber::from(1),
    };
    read_column(inputs, input, &field.column).map(|column| SourceColumn { input, column })
}

/// Copied values have one physical source. Generated values and a union with two possible
/// origins cannot be narrowed to a single source by the screen.
fn origin(
    call: &OperatorCall,
    inputs: &[&Shape],
    position: ryo_table::Count,
    name: &ColumnName,
) -> Option<SourceColumn> {
    use OperatorCall as Call;
    let pos = usize::from(position);
    let named = |input: InputNumber, spelling: &ColumnName| {
        read_column(inputs, input, spelling).map(|column| SourceColumn { input, column })
    };
    match call {
        Call::Select(args) => match &args.columns {
            SelectedColumns::All => inputs
                .iter()
                .enumerate()
                .find_map(|(index, _)| named(index.into(), name)),
            SelectedColumns::Items(items) => match &crate::operator_catalog::service::items(items)
                .get(pos)?
                .value
            {
                PlanExpression::Column(reference) => source(args, inputs, reference),
                PlanExpression::And(_)
                | PlanExpression::Call(_)
                | PlanExpression::Compare(_)
                | PlanExpression::In(_)
                | PlanExpression::List(_)
                | PlanExpression::Literal(_)
                | PlanExpression::Not(_)
                | PlanExpression::NotIn(_)
                | PlanExpression::Number(_)
                | PlanExpression::Or(_) => None,
            },
        },
        Call::AsOf(args) => side_origin(inputs, args.output.get(pos)?),
        Call::OrderedMatch(args) => side_origin(inputs, args.output.get(pos)?),
        Call::Difference(args) | Call::Intersection(args) => named(
            args.written_inputs
                .0
                .iter()
                .position(|step| *step == args.left)?
                .into(),
            name,
        ),
        Call::Project(args) => named(0.into(), args.columns.get(pos)?),
        Call::GroupCount(args) => named(0.into(), args.keys.get(pos)?),
        Call::GroupDigest(args) => named(0.into(), args.keys.get(pos)?),
        Call::Closure(args) | Call::Follow(args) => {
            if let EdgeKeys::Written(keys) = &args.keys
                && pos < keys.len()
            {
                named(0.into(), name)
            } else {
                None
            }
        }
        Call::Rows(_) | Call::Union(_) | Call::Cycles(_) => None,
        Call::OrderedDfs(args) => {
            if pos < args.keys.len() + 1 {
                named(0.into(), name)
            } else if pos < args.keys.len() + 4 {
                named(1.into(), name)
            } else {
                None
            }
        }
        Call::Worklist(args) => {
            if pos <= args.root_keys.len() {
                named(
                    args.written_inputs
                        .0
                        .iter()
                        .position(|step| *step == args.from)?
                        .into(),
                    name,
                )
            } else {
                None
            }
        }
        // These operators retain the ordered prefix unchanged. A column appended with
        // the same spelling as an existing one is still a new value.
        Call::Antijoin(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Capture(_)
        | Call::Extend(_)
        | Call::FitsRendered(_)
        | Call::GroupMax(_)
        | Call::GroupMin(_)
        | Call::GroupOrdinal(_)
        | Call::Order(_)
        | Call::Prefixes(_)
        | Call::Rank(_)
        | Call::RenderSyntax(_)
        | Call::Replace(_)
        | Call::SourceMatches(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_)
        | Call::SubtreeClass(_)
        | Call::Words(_) => prefix(inputs.first()?, position, name),
    }
}

/// Appended fields can reuse an existing spelling; only original positions retain their source.
fn prefix(shape: &Shape, position: ryo_table::Count, name: &ColumnName) -> Option<SourceColumn> {
    if columns(shape).get(usize::from(position))?.name != *name {
        return None;
    }
    let Ok(ordinal) = u32::try_from(usize::from(position)) else {
        return None;
    };
    Some(SourceColumn {
        input: 0.into(),
        column: ordinal.into(),
    })
}

/// Recognize a row-dependent pattern that can fail during evaluation.
fn pattern_binding(expr: &PlanExpression) -> PatternBinding {
    use PlanExpression as Expr;
    let dynamic = |inner: &PlanExpression| pattern_binding(inner) == PatternBinding::PerRow;
    let depends = match expr {
        Expr::Call(call) => {
            (call.function == Function::Matches
                && !matches!(
                    call.arguments.get(1),
                    Some(Expr::Literal(PlanConstant::Text(_)))
                ))
                || call.arguments.iter().any(dynamic)
        }
        Expr::And(pair) | Expr::Or(pair) | Expr::In(pair) | Expr::NotIn(pair) => {
            dynamic(&pair.left) || dynamic(&pair.right)
        }
        Expr::Compare(pair) => dynamic(&pair.left) || dynamic(&pair.right),
        Expr::Not(value) => dynamic(value),
        Expr::List(values) => values.iter().any(dynamic),
        Expr::Column(_) | Expr::Literal(_) | Expr::Number(_) => false,
    };
    if depends {
        PatternBinding::PerRow
    } else {
        PatternBinding::Literal
    }
}

/// Classify which inputs or rows can expose a refusal.
fn failure(call: &OperatorCall, inputs: &[&Shape], scope: StepScope) -> RowFailure {
    use OperatorCall as Call;
    let kind = |name: &ColumnName| {
        let ordinal = read_column(inputs, 0.into(), name)?;
        let Ok(index) = usize::try_from(u32::from(ordinal)) else {
            return None;
        };
        let field = columns(inputs.first()?).get(index)?;
        Some((ordinal, field.kind))
    };
    match call {
        Call::Replace(args)
            if scope == StepScope::PerFile
                && matches!(
                    kind(&args.text),
                    Some((_, CellKind::Symbol | CellKind::File))
                ) =>
        {
            RowFailure::Never
        }
        Call::SourceMatches(args)
            if scope == StepScope::PerFile
                && matches!(args.base_line, OptionalColumn::Unwritten) =>
        {
            match kind(&args.span) {
                Some((ordinal, CellKind::Span)) => RowFailure::UnlessLocated(ordinal),
                _ => RowFailure::OnRows(only(0.into())),
            }
        }
        Call::Replace(_)
        | Call::RenderSyntax(_)
        | Call::FitsRendered(_)
        | Call::SourceMatches(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_) => RowFailure::OnRows(only(0.into())),
        Call::OrderedMatch(_) | Call::OrderedDfs(_) | Call::Worklist(_) => {
            RowFailure::OnRows(all(inputs))
        }
        Call::Select(args)
            if matches!(&args.condition,RowCondition::Tested(test) if pattern_binding(crate::compare::service::expression(test)) == PatternBinding::PerRow)
                || matches!(&args.columns,SelectedColumns::Items(items) if crate::operator_catalog::service::items(items).iter().any(|item|pattern_binding(&item.value) == PatternBinding::PerRow)) =>
        {
            RowFailure::OnRows(all(inputs))
        }
        Call::Antijoin(_)
        | Call::AsOf(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Capture(_)
        | Call::Closure(_)
        | Call::Cycles(_)
        | Call::Difference(_)
        | Call::Extend(_)
        | Call::Follow(_)
        | Call::GroupCount(_)
        | Call::GroupDigest(_)
        | Call::GroupMax(_)
        | Call::GroupMin(_)
        | Call::GroupOrdinal(_)
        | Call::Intersection(_)
        | Call::Order(_)
        | Call::Prefixes(_)
        | Call::Project(_)
        | Call::Rank(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::SubtreeClass(_)
        | Call::Union(_)
        | Call::Words(_) => RowFailure::Never,
    }
}

/// Summarize only facts representable by the public screen contract; the screen owns witness algebra.
pub(crate) fn describe(
    call: &OperatorCall,
    inputs: &[&Shape],
    output: &Shape,
    scope: StepScope,
    symbols: &mut impl Intern,
) -> StepSummary {
    let mut predicates = Vec::new();
    if let OperatorCall::Select(select) = call
        && let RowCondition::Tested(expression) = &select.condition
    {
        crate::prepare::concepts::predicates::schema::tests(
            select,
            inputs,
            crate::compare::service::expression(expression),
            symbols,
            &mut predicates,
        );
    }
    StepSummary {
        gate: gate(call, inputs),
        fails: failure(call, inputs, scope),
        columns: columns(output)
            .iter()
            .enumerate()
            .map(|(position, field)| {
                origin(call, inputs, position.into(), &field.name).map_or(
                    ColumnOrigin::Made,
                    |source| ColumnOrigin::Input {
                        input: source.input,
                        column: source.column,
                    },
                )
            })
            .collect(),
        tests: predicates.into(),
    }
}
