//! Gather physical demand from each rule's reachable inputs.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::predicates::schema::{GlobBudget, SourceColumn};
use crate::prepare::schema::PatternBinding;
use crate::prepare::types::{
    BoundSource, ColumnSet, Demand, InputDemand, LogicalProgram, PreparedProgram, Producer,
    RuleFault,
};
use crate::steps::types::PlanNodeId;
use rustc_hash::FxHashMap;
use ryo_table::table::schema::ColumnNumber;
/// Merge multiple physical projections of the same provider in first-demand order.
fn merge_columns(prior: &mut InputDemand, another: &InputDemand) {
    if let (Demand::Columns(before), Demand::Columns(after)) = (&mut prior.demand, &another.demand)
        && !after.0.iter().all(|column| before.0.contains(column))
    {
        let mut merged = std::mem::take(&mut before.0).into_vec();
        for &column in &after.0 {
            if !merged.contains(&column) {
                merged.push(column);
            }
        }
        before.0 = merged.into();
    }
}
impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::interface::DemandsServicePort for Owner
{
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::collect_demands)).into(),
            || {
                let graph = graph.as_mut();
                let mut visited = vec![None; graph.nodes.len()];
                let mut pending = Vec::new();
                let mut global = FxHashMap::default();
                for output in &logical.as_ref().emits {
                    let rule = &output.rule;
                    let node = &output.node;
                    let root = graph
                        .nodes
                        .get(plan_index(*node).0)
                        .ok_or(OperatorFault::MissingInput)?;
                    if let Some(fault) = root.fault.as_ref().or_else(|| admission_faults.get(node))
                    {
                        graph.refused.push(RuleFault {
                            rule: *rule,
                            fault: fault.clone(),
                        });
                        continue;
                    }
                    let wanted = graph.rule_demands.entry(*rule).or_default();
                    pending.push(*node);
                    while let Some(id) = pending.pop() {
                        let index = plan_index(id).0;
                        if visited
                            .get_mut(index)
                            .ok_or(OperatorFault::MissingInput)?
                            .replace(*rule)
                            == Some(*rule)
                        {
                            continue;
                        }
                        let bound = graph.nodes.get(index).ok_or(OperatorFault::MissingInput)?;
                        for (ordinal, producer) in bound.producers.iter().enumerate() {
                            match producer {
                                Producer::Node(prior) => pending.push(*prior),
                                Producer::Relation(relation) => {
                                    let shape = bound
                                        .source_shapes
                                        .get(ordinal)
                                        .ok_or(OperatorFault::MissingInput)?;
                                    let physical = match bound
                                        .sources
                                        .get(ordinal)
                                        .ok_or(OperatorFault::MissingInput)?
                                    {
                                        BoundSource::Tree { columns, .. } => columns.clone(),
                                        BoundSource::Node(_)
                                        | BoundSource::Catalog { .. }
                                        | BoundSource::Other => (0..shape.as_ref().len())
                                            .map(|offset| {
                                                u32::try_from(offset).map(ColumnNumber::from)
                                            })
                                            .collect::<Result<_, _>>()
                                            .map_err(|_overflow| OperatorFault::ShapeMismatch)?,
                                    };
                                    let demand = InputDemand {
                                        input: *relation,
                                        demand: Demand::Columns(ColumnSet(physical)),
                                    };
                                    if let Some(prior) =
                                        wanted.iter_mut().find(|entry| entry.input == *relation)
                                    {
                                        merge_columns(prior, &demand);
                                    } else {
                                        wanted.push(demand.clone());
                                    }
                                    let slot = global
                                        .entry(*relation)
                                        .or_insert_with(|| graph.demands.len());
                                    if let Some(prior) = graph.demands.get_mut(*slot) {
                                        merge_columns(prior, &demand);
                                    } else {
                                        graph.demands.push(demand);
                                    }
                                }
                                Producer::Frontier(_)
                                | Producer::Hosted(_)
                                | Producer::Supplied(_)
                                | Producer::Observation(_) => {}
                            }
                        }
                    }
                    wanted.shrink_to_fit();
                }
                graph.demands.shrink_to_fit();
                graph.refused.shrink_to_fit();
                Ok(())
            },
        )
    }
    fn tests(
        &self,
        select: &crate::operator_catalog::types::SelectArguments,
        shapes: &[&ryo_table::table::schema::Shape],
        expr: &crate::compare::types::PlanExpression,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        output: &mut Vec<crate::prepare::types::StepTest>,
    ) where
        Self: crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
    {
        use crate::compare::types::{Function, PlanConstant, PlanExpression};
        if let PlanExpression::And(pair) = expr {
            self.tests(select, shapes, &pair.left, symbols, output);
            self.tests(select, shapes, &pair.right, symbols, output);
            return;
        }
        let mut words = Vec::new();
        let (function, column) = if let Some(column) = literals(
            expr,
            &mut words,
            &mut GlobBudget {
                calls: 32.into(),
                bytes: (16 * 1024).into(),
            },
        ) {
            (Function::GlobAny, column)
        } else if let PlanExpression::Call(call) = expr
            && matches!(
                call.function,
                Function::StartsWith
                    | Function::EndsWith
                    | Function::Matches
                    | Function::NaturalLess
                    | Function::NumericGreaterOrEqual
                    | Function::FloatTextGreaterOrEqual
                    | Function::IntegerSuccessor
            )
            && let [
                PlanExpression::Column(column),
                PlanExpression::Literal(PlanConstant::Text(literal)),
            ] = call.arguments.as_slice()
        {
            words.clear();
            words.push(literal);
            (call.function, column)
        } else {
            return;
        };
        if !words.is_empty()
            && let Some(source) = source(select, shapes, column)
        {
            output.push(crate::prepare::types::StepTest {
                input: source.input,
                column: source.column,
                function,
                literals: words
                    .into_iter()
                    .map(|text| {
                        self.literals()
                            .intern(symbols, text.as_ref().as_bytes().into())
                    })
                    .collect(),
            });
        }
    }
    fn describe(
        &self,
        call: &crate::operator_catalog::types::OperatorCall,
        inputs: &[&ryo_table::table::schema::Shape],
        output: &ryo_table::table::schema::Shape,
        scope: crate::prepare::types::StepScope,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> crate::prepare::types::StepSummary
    where
        Self: crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
    {
        use crate::operands::types::RowCondition;
        use crate::prepare::types::{ColumnOrigin, StepSummary};
        let mut predicates = Vec::new();
        if let crate::operator_catalog::types::OperatorCall::Select(select) = call
            && let RowCondition::Tested(expression) = &select.condition
        {
            self.tests(
                select,
                inputs,
                crate::compare::service::expression(expression),
                symbols,
                &mut predicates,
            );
        }
        StepSummary {
            gate: step_gate(call, inputs),
            fails: failure(call, inputs, scope),
            columns: output
                .as_ref()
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
}

/// Convert a prepared node identifier to its offset in worker and plan storage.
pub(crate) fn plan_index(node: PlanNodeId) -> crate::steps::types::NodeAddress {
    crate::steps::types::NodeAddress(usize::try_from(u32::from(node)).unwrap_or(usize::MAX))
}

/// Resolve a named input column when its schema is available.
pub(crate) fn read_column(
    shapes: &[&ryo_table::table::schema::Shape],
    input: crate::prepare::types::InputNumber,
    name: &ryo_table::table::types::ColumnName,
) -> Option<ColumnNumber> {
    let Ok(column) =
        ColumnNumber::try_from((*shapes.get(usize::from(input))?, name.as_ref().into()))
    else {
        return None;
    };
    Some(column)
}

/// Trace one output column to the input that supplies its values.
pub(crate) fn source(
    select: &crate::operator_catalog::types::SelectArguments,
    shapes: &[&ryo_table::table::schema::Shape],
    column: &crate::compare::types::ExpressionColumn,
) -> Option<SourceColumn> {
    select
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| {
            column.alias == crate::compare::types::SourceAlias::Unwritten
                || source.alias == column.alias
                || (shapes.len() == 1
                    && source.alias == crate::compare::types::SourceAlias::Unwritten)
        })
        .find_map(|(input, _)| {
            read_column(shapes, input.into(), &column.column).map(|column| SourceColumn {
                input: input.into(),
                column,
            })
        })
}

/// Whether a literal spelling is free of glob metacharacters so `GlobAny` matches exact equality.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WildcardStatus {
    /// Contains no glob metacharacters.
    Plain,
    /// Contains at least one glob metacharacter.
    HasWildcard,
}

/// Inspect a literal spelling for glob metacharacters so `GlobAny` matches exact equality only.
fn wildcard_status(text: &crate::compare::types::LiteralText) -> WildcardStatus {
    if text
        .as_ref()
        .as_bytes()
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
    {
        WildcardStatus::HasWildcard
    } else {
        WildcardStatus::Plain
    }
}

/// Charge one literal against the screen byte budget and append it to `result`.
fn push_literal<'a>(
    text: &'a crate::compare::types::LiteralText,
    result: &mut Vec<&'a crate::compare::types::LiteralText>,
    budget: &mut GlobBudget,
) -> Option<()> {
    budget.bytes = usize::from(budget.bytes)
        .checked_sub(text.as_ref().len().checked_add(1)?)?
        .into();
    result.push(text);
    Some(())
}

/// The recorded file predicate is usable only when every branch describes the same source
/// column. Build 139 bounds both the disjunction (32 calls) and the literal bytes (16 KiB).
fn literals<'a>(
    expr: &'a crate::compare::types::PlanExpression,
    result: &mut Vec<&'a crate::compare::types::LiteralText>,
    budget: &mut GlobBudget,
) -> Option<&'a crate::compare::types::ExpressionColumn> {
    use crate::compare::types::{Comparator, Function, PlanConstant, PlanExpression};
    match expr {
        PlanExpression::Or(pair) => {
            let left = literals(&pair.left, result, budget)?;
            let right = literals(&pair.right, result, budget)?;
            (left == right).then_some(left)
        }
        PlanExpression::Call(call) if call.function == Function::GlobAny => {
            let [PlanExpression::Column(column), pattern] = call.arguments.as_slice() else {
                return None;
            };
            budget.calls = usize::from(budget.calls).checked_sub(1)?.into();
            let mut add = |candidate: &'a PlanExpression| {
                let PlanExpression::Literal(PlanConstant::Text(text)) = candidate else {
                    return None;
                };
                push_literal(text, result, budget)
            };
            if let PlanExpression::List(list) = pattern {
                for term in list {
                    add(term)?;
                }
            } else {
                add(pattern)?;
            }
            Some(column)
        }
        PlanExpression::Compare(cmp) if cmp.comparator == Comparator::Equal => {
            let ((
                PlanExpression::Column(column),
                PlanExpression::Literal(PlanConstant::Text(text)),
            )
            | (
                PlanExpression::Literal(PlanConstant::Text(text)),
                PlanExpression::Column(column),
            )) = (cmp.left.as_ref(), cmp.right.as_ref())
            else {
                return None;
            };
            if wildcard_status(text) != WildcardStatus::Plain {
                return None;
            }
            budget.calls = usize::from(budget.calls).checked_sub(1)?.into();
            push_literal(text, result, budget)?;
            Some(column)
        }
        PlanExpression::In(pair) => {
            let (PlanExpression::Column(column), PlanExpression::List(items)) =
                (pair.left.as_ref(), pair.right.as_ref())
            else {
                return None;
            };
            budget.calls = usize::from(budget.calls).checked_sub(1)?.into();
            for term in items {
                let PlanExpression::Literal(PlanConstant::Text(text)) = term else {
                    return None;
                };
                if wildcard_status(text) != WildcardStatus::Plain {
                    return None;
                }
                push_literal(text, result, budget)?;
            }
            Some(column)
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_) => None,
    }
}

/// Require the sole producer at the supplied logical position.
fn only(input: crate::prepare::types::InputNumber) -> crate::prepare::types::InputSet {
    crate::prepare::types::InputSet(vec![input].into())
}

/// Return all input positions, in plan order.
fn all(inputs: &[&ryo_table::table::schema::Shape]) -> crate::prepare::types::InputSet {
    crate::prepare::types::InputSet(
        (0..inputs.len())
            .map(crate::prepare::types::InputNumber::from)
            .collect(),
    )
}

/// Determine which empty inputs prove the output is empty.
fn step_gate(
    call: &crate::operator_catalog::types::OperatorCall,
    inputs: &[&ryo_table::table::schema::Shape],
) -> crate::prepare::types::Gate {
    use crate::operator_catalog::types::OperatorCall as Call;
    use crate::prepare::types::{Gate, InputNumber, InputSet};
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
    inputs: &[&ryo_table::table::schema::Shape],
    field: &crate::operands::types::OutputColumn,
) -> Option<SourceColumn> {
    use crate::operands::types::Side;
    use crate::prepare::types::InputNumber;
    let input = match field.side {
        Side::Left => InputNumber::from(0),
        Side::Right => InputNumber::from(1),
    };
    read_column(inputs, input, &field.column).map(|column| SourceColumn { input, column })
}

/// Copied values have one physical source. Generated values and a union with two possible
/// origins cannot be narrowed to a single source by the screen.
fn origin(
    call: &crate::operator_catalog::types::OperatorCall,
    inputs: &[&ryo_table::table::schema::Shape],
    position: ryo_table::table::types::Count,
    name: &ryo_table::table::types::ColumnName,
) -> Option<SourceColumn> {
    use crate::compare::types::PlanExpression;
    use crate::operands::types::{EdgeKeys, SelectedColumns};
    use crate::operator_catalog::types::OperatorCall as Call;
    use crate::prepare::types::InputNumber;
    let pos = usize::from(position);
    let named = |input: InputNumber, spelling: &ryo_table::table::types::ColumnName| {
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
fn prefix(
    shape: &ryo_table::table::schema::Shape,
    position: ryo_table::table::types::Count,
    name: &ryo_table::table::types::ColumnName,
) -> Option<SourceColumn> {
    if shape.as_ref().get(usize::from(position))?.name != *name {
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
fn pattern_binding(expr: &crate::compare::types::PlanExpression) -> PatternBinding {
    use crate::compare::types::{Function, PlanConstant, PlanExpression as Expr};
    let dynamic = |inner: &Expr| pattern_binding(inner) == PatternBinding::PerRow;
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
fn failure(
    call: &crate::operator_catalog::types::OperatorCall,
    inputs: &[&ryo_table::table::schema::Shape],
    scope: crate::prepare::types::StepScope,
) -> crate::prepare::types::RowFailure {
    use crate::operands::types::{OptionalColumn, RowCondition, SelectedColumns};
    use crate::operator_catalog::types::OperatorCall as Call;
    use crate::prepare::types::{RowFailure, StepScope};
    use ryo_table::table::types::{CellKind, ColumnName};
    let kind = |name: &ColumnName| {
        let ordinal = read_column(inputs, 0.into(), name)?;
        let Ok(index) = usize::try_from(u32::from(ordinal)) else {
            return None;
        };
        let field = inputs.first()?.as_ref().get(index)?;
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
            if matches!(&args.condition, RowCondition::Tested(test) if pattern_binding(crate::compare::service::expression(test)) == PatternBinding::PerRow)
                || matches!(&args.columns, SelectedColumns::Items(items) if crate::operator_catalog::service::items(items).iter().any(|item| pattern_binding(&item.value) == PatternBinding::PerRow)) =>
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

/// Deduplicate an owned `Shape` against `interned` so identical shapes share one `Arc`.
pub(in crate::prepare) fn intern_shape(
    interned: &mut crate::prepare::types::InternedShapes,
    shape: ryo_table::table::schema::Shape,
) -> ryo_table::table::schema::Shape {
    use std::hash::{Hash as _, Hasher as _};
    let cols = shape.as_ref();
    let mut hasher = rustc_hash::FxHasher::default();
    cols.hash(&mut hasher);
    let key = crate::prepare::types::InternedShapeHash(hasher.finish());
    if let Some(bucket) = interned.buckets.get(&key) {
        for idx in std::iter::once(bucket.first).chain(bucket.extra.iter().copied()) {
            if let Some(existing) = interned.shapes.get(idx.0)
                && existing.as_ref() == cols
            {
                return existing.clone();
            }
        }
    }
    let idx = crate::prepare::types::InternedShapeIndex(interned.shapes.len());
    interned.shapes.push(shape.clone());
    match interned.buckets.entry(key) {
        std::collections::hash_map::Entry::Vacant(slot) => {
            let _bucket = slot.insert(crate::prepare::types::InternedShapeBucket {
                first: idx,
                extra: Vec::new(),
            });
        }
        std::collections::hash_map::Entry::Occupied(mut slot) => {
            slot.get_mut().extra.push(idx);
        }
    }
    shape
}

use ryo_symbols::intern::interface::InternServicePort as _;
