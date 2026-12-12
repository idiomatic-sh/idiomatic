//! Typed operator call builders for relational, graph, and grouping operators.

use crate::expansion::concepts::arguments::service::{
    arg_err, has_arg, take_column, take_columns, take_constant, take_optional_column, take_step,
};
use crate::expansion::concepts::parsers::service::{
    ConstantRows, take_bound, take_direction, take_edges, take_extended_values, take_group_order,
    take_order_by, take_output_columns,
};
use crate::expansion::concepts::state::types::{
    ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, OperatorSpelling,
};
use crate::expansion::concepts::text_ops::service::TextCalls;
use crate::expansion::constants::{
    ARG_AFTER, ARG_BEFORE, ARG_COLUMN, ARG_COLUMNS, ARG_COUNT, ARG_DESTINATION, ARG_DIGEST,
    ARG_DISTINCT, ARG_DOMAIN, ARG_EDGE, ARG_EDGES, ARG_FROM, ARG_KEYS, ARG_LATTICE, ARG_LEFT,
    ARG_LEFT_ON, ARG_LEFT_ORDER, ARG_LOWER, ARG_ORDER, ARG_OUTPUT, ARG_POSITION, ARG_RANK,
    ARG_RELATION, ARG_RIGHT, ARG_RIGHT_ON, ARG_RIGHT_ORDER, ARG_ROOT, ARG_SETS, ARG_SOURCE,
    ARG_STATE, ARG_STEP, ARG_TEXT, ARG_UPPER, ARG_WORD,
};
use crate::lower::types::{PlanLoweringError, WrittenText};
use instrumentation::Instruments;
use ryo_operators::{
    AntijoinArguments, AsOfArguments, AxisArguments, CountedRows, CyclesArguments, ExistsMark,
    ExtendArguments, GroupCountArguments, GroupDigestArguments, GroupOrdinalArguments,
    OperatorCall, OperatorLookup, OperatorName, OptionalColumn, OrderArguments,
    OrderedDfsArguments, OrderedMatchArguments, ProjectArguments, RankArguments, RowsArguments,
    SetArguments, SharedRows, StepInputs, StepNumber, UnionArguments, WordsArguments,
    WorklistArguments,
};

/// Build ordered calls from the lowered arguments of one invocation.
#[derive(Debug)]
pub(crate) struct OperatorCalls<I> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolve span, text and tree transformations.
    text: TextCalls<I>,
    /// Decode all rows in the caller’s column order.
    rows: ConstantRows<I>,
}
impl<I: Instruments> OperatorCalls<I> {
    /// Bind operator construction to the expansion service's instruments.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            rows: ConstantRows::new(instruments.clone()),
            text: TextCalls::new(instruments.clone()),
            instruments,
        }
    }

    /// Build the typed [`OperatorCall`] for one operator call, rejecting missing/extra/malformed arguments.
    pub(crate) fn build_operator_call(
        &self,
        lookup: OperatorLookup,
        operator: OperatorSpelling<'_>,
        arguments: Vec<LoweredArg>,
        written_inputs: Vec<StepNumber>,
    ) -> Result<OperatorCall, PlanLoweringError> {
        let point = concat!(module_path!(), stringify!(::build_operator_call)).into();
        self.instruments.measure(point, || {
            let mut given = GivenArgs {
                operator,
                arguments,
                written_inputs,
            };
            let OperatorLookup::Named(op_name) = lookup else {
                return Err(unknown_operator(operator));
            };
            let call = match op_name {
                OperatorName::Union => OperatorCall::Union(UnionArguments {
                    left: take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    extra: Vec::new(),
                }),
                OperatorName::Difference => OperatorCall::Difference(SetArguments {
                    left: take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    written_inputs: StepInputs(given.written_inputs.clone()),
                }),
                OperatorName::Intersection => OperatorCall::Intersection(SetArguments {
                    left: take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    written_inputs: StepInputs(given.written_inputs.clone()),
                }),
                OperatorName::Antijoin => OperatorCall::Antijoin(AntijoinArguments {
                    left: take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    left_on: take_columns(&mut given, ArgKeyRef(ARG_LEFT_ON))?,
                    right_on: take_columns(&mut given, ArgKeyRef(ARG_RIGHT_ON))?,
                }),
                OperatorName::AsOf => build_as_of(&mut given)?,
                OperatorName::OrderedMatch => build_ordered_match(&mut given)?,
                OperatorName::Axis => OperatorCall::Axis(AxisArguments {
                    from: take_step(&mut given, ArgKeyRef(ARG_FROM))?,
                    relation: take_step(&mut given, ArgKeyRef(ARG_RELATION))?,
                    direction: take_direction(&mut given)?,
                    domain: take_step(&mut given, ArgKeyRef(ARG_DOMAIN))?,
                    exists: ExistsMark::Unmarked,
                }),
                OperatorName::Closure => OperatorCall::Closure(take_edges(&mut given)?),
                OperatorName::Follow => OperatorCall::Follow(take_edges(&mut given)?),
                OperatorName::Cycles => OperatorCall::Cycles(CyclesArguments {
                    edges: take_step(&mut given, ArgKeyRef(ARG_EDGES))?,
                    source: take_column(&mut given, ArgKeyRef(ARG_SOURCE))?,
                    destination: take_column(&mut given, ArgKeyRef(ARG_DESTINATION))?,
                }),
                OperatorName::OrderedDfs => build_ordered_dfs(&mut given)?,
                OperatorName::Worklist => build_worklist(&mut given)?,
                other @ (OperatorName::GroupCount
                | OperatorName::GroupDigest
                | OperatorName::GroupMin
                | OperatorName::GroupMax
                | OperatorName::GroupOrdinal
                | OperatorName::Order
                | OperatorName::Project
                | OperatorName::Extend
                | OperatorName::Rows
                | OperatorName::Rank
                | OperatorName::Words) => self.build_group_or_literal_call(&mut given, other)?,
                other @ (OperatorName::SpanBounds
                | OperatorName::SpanBetween
                | OperatorName::Replace
                | OperatorName::SourceMatches
                | OperatorName::Capture
                | OperatorName::FitsRendered
                | OperatorName::RenderSyntax
                | OperatorName::Prefixes
                | OperatorName::SubtreeClass) => {
                    self.text.build_text_and_tree_call(&mut given, other)?
                }
                OperatorName::Join | OperatorName::Base | OperatorName::Select => {
                    return Err(unknown_operator(operator));
                }
            };
            if let Some(extra) = given.arguments.first() {
                return Err(arg_err(&given, ArgKeyRef(&extra.name.0)));
            }
            Ok(call)
        })
    }
    /// Build group, order, literal, or word operator calls.
    fn build_group_or_literal_call(
        &self,
        given: &mut GivenArgs<'_>,
        op_name: OperatorName,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(match op_name {
            OperatorName::GroupCount => OperatorCall::GroupCount(GroupCountArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
                count: take_column(given, ArgKeyRef(ARG_COUNT))?,
                distinct: match take_optional_column(given, ArgKeyRef(ARG_DISTINCT))? {
                    OptionalColumn::Unwritten => CountedRows::Every,
                    OptionalColumn::Written(col) => CountedRows::Distinct(col),
                },
            }),
            OperatorName::GroupDigest => OperatorCall::GroupDigest(GroupDigestArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
                distinct: take_column(given, ArgKeyRef(ARG_DISTINCT))?,
                digest: take_column(given, ArgKeyRef(ARG_DIGEST))?,
                count: take_column(given, ArgKeyRef(ARG_COUNT))?,
            }),
            OperatorName::GroupMin => OperatorCall::GroupMin(take_group_order(given)?),
            OperatorName::GroupMax => OperatorCall::GroupMax(take_group_order(given)?),
            OperatorName::GroupOrdinal => OperatorCall::GroupOrdinal(GroupOrdinalArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
                order: take_column(given, ArgKeyRef(ARG_ORDER))?,
                output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            }),
            OperatorName::Order => OperatorCall::Order(OrderArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
                by: take_order_by(given)?,
                position: take_column(given, ArgKeyRef(ARG_POSITION))?,
                rank: take_column(given, ArgKeyRef(ARG_RANK))?,
                step: take_column(given, ArgKeyRef(ARG_STEP))?,
            }),
            OperatorName::Project => OperatorCall::Project(ProjectArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                columns: take_columns(given, ArgKeyRef(ARG_COLUMNS))?,
            }),
            OperatorName::Extend => OperatorCall::Extend(ExtendArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                values: take_extended_values(given)?,
            }),
            OperatorName::Rows => {
                let columns = take_columns(given, ArgKeyRef(ARG_COLUMNS))?;
                let rows = self.rows.take_constant_rows(given, &columns)?;
                OperatorCall::Rows(SharedRows::from(RowsArguments { rows, columns }))
            }
            OperatorName::Rank => OperatorCall::Rank(RankArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                column: take_column(given, ArgKeyRef(ARG_COLUMN))?,
                sets: take_constant(given, ArgKeyRef(ARG_SETS))?,
                output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            }),
            OperatorName::Words => OperatorCall::Words(WordsArguments {
                from: take_step(given, ArgKeyRef(ARG_FROM))?,
                text: take_column(given, ArgKeyRef(ARG_TEXT))?,
                word: take_column(given, ArgKeyRef(ARG_WORD))?,
            }),
            OperatorName::Join
            | OperatorName::Base
            | OperatorName::Select
            | OperatorName::Antijoin
            | OperatorName::AsOf
            | OperatorName::Axis
            | OperatorName::Capture
            | OperatorName::Closure
            | OperatorName::Cycles
            | OperatorName::Difference
            | OperatorName::FitsRendered
            | OperatorName::Follow
            | OperatorName::Intersection
            | OperatorName::OrderedDfs
            | OperatorName::OrderedMatch
            | OperatorName::Prefixes
            | OperatorName::RenderSyntax
            | OperatorName::Replace
            | OperatorName::SourceMatches
            | OperatorName::SpanBetween
            | OperatorName::SpanBounds
            | OperatorName::SubtreeClass
            | OperatorName::Union
            | OperatorName::Worklist => return Err(unknown_operator(given.operator)),
        })
    }
}

/// Build an unknown-operator refusal for `operator`.
pub(crate) fn unknown_operator(operator: OperatorSpelling<'_>) -> PlanLoweringError {
    PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(operator.0.to_owned()),
        argument: WrittenText::from(operator.0.to_owned()),
    }
}

/// Build an `as-of` operator call from consumed arguments.
fn build_as_of(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    Ok(OperatorCall::AsOf(AsOfArguments {
        left: take_step(given, ArgKeyRef(ARG_LEFT))?,
        right: take_step(given, ArgKeyRef(ARG_RIGHT))?,
        left_on: take_columns(given, ArgKeyRef(ARG_LEFT_ON))?,
        right_on: take_columns(given, ArgKeyRef(ARG_RIGHT_ON))?,
        left_order: take_column(given, ArgKeyRef(ARG_LEFT_ORDER))?,
        right_order: take_column(given, ArgKeyRef(ARG_RIGHT_ORDER))?,
        bound: take_bound(given)?,
        output: take_output_columns(given)?,
    }))
}

/// Build an `ordered-match` operator call from consumed arguments.
fn build_ordered_match(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
        left: take_step(given, ArgKeyRef(ARG_LEFT))?,
        right: take_step(given, ArgKeyRef(ARG_RIGHT))?,
        left_on: take_columns(given, ArgKeyRef(ARG_LEFT_ON))?,
        right_on: take_columns(given, ArgKeyRef(ARG_RIGHT_ON))?,
        left_order: take_column(given, ArgKeyRef(ARG_LEFT_ORDER))?,
        right_order: take_column(given, ArgKeyRef(ARG_RIGHT_ORDER))?,
        output: take_output_columns(given)?,
    }))
}

/// Build an `ordered-dfs` operator call from consumed arguments.
fn build_ordered_dfs(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    Ok(OperatorCall::OrderedDfs(OrderedDfsArguments {
        from: take_step(given, ArgKeyRef(ARG_FROM))?,
        root: take_column(given, ArgKeyRef(ARG_ROOT))?,
        edges: take_step(given, ArgKeyRef(ARG_EDGES))?,
        source: take_column(given, ArgKeyRef(ARG_SOURCE))?,
        destination: take_column(given, ArgKeyRef(ARG_DESTINATION))?,
        order: take_column(given, ArgKeyRef(ARG_ORDER))?,
        edge: take_column(given, ArgKeyRef(ARG_EDGE))?,
        keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
        output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
    }))
}

/// Build `worklist` operator call from consumed arguments.
fn build_worklist(given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
    let keys = match has_arg(given, ArgKeyRef(ARG_KEYS)) {
        GivenArgPresence::Present => take_columns(given, ArgKeyRef(ARG_KEYS))?,
        GivenArgPresence::Absent => Vec::new(),
    };
    Ok(OperatorCall::Worklist(WorklistArguments {
        from: take_step(given, ArgKeyRef(ARG_FROM))?,
        edges: take_step(given, ArgKeyRef(ARG_EDGES))?,
        lattice: take_step(given, ArgKeyRef(ARG_LATTICE))?,
        root: take_column(given, ArgKeyRef(ARG_ROOT))?,
        state: take_column(given, ArgKeyRef(ARG_STATE))?,
        source: take_column(given, ArgKeyRef(ARG_SOURCE))?,
        destination: take_column(given, ArgKeyRef(ARG_DESTINATION))?,
        order: take_column(given, ArgKeyRef(ARG_ORDER))?,
        before: take_column(given, ArgKeyRef(ARG_BEFORE))?,
        output: take_column(given, ArgKeyRef(ARG_OUTPUT))?,
        after: take_column(given, ArgKeyRef(ARG_AFTER))?,
        lower: take_column(given, ArgKeyRef(ARG_LOWER))?,
        upper: take_column(given, ArgKeyRef(ARG_UPPER))?,
        root_keys: keys.clone(),
        edge_keys: keys,
        written_inputs: StepInputs(given.written_inputs.clone()),
    }))
}
