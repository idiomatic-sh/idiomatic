//! Build typed operator calls and reject unconsumed arguments.

use super::constants::POINT_BUILD_OPERATOR_CALL;
use crate::arguments::constants::{
    ARG_AFTER, ARG_BEFORE, ARG_COLUMN, ARG_COLUMNS, ARG_COUNT, ARG_DESTINATION, ARG_DIGEST,
    ARG_DISTINCT, ARG_DOMAIN, ARG_EDGE, ARG_EDGES, ARG_FROM, ARG_KEYS, ARG_LATTICE, ARG_LEFT,
    ARG_LEFT_ON, ARG_LEFT_ORDER, ARG_LOWER, ARG_ORDER, ARG_OUTPUT, ARG_POSITION, ARG_RANK,
    ARG_RELATION, ARG_RIGHT, ARG_RIGHT_ON, ARG_RIGHT_ORDER, ARG_ROOT, ARG_SETS, ARG_SOURCE,
    ARG_STATE, ARG_STEP, ARG_TEXT, ARG_UPPER, ARG_WORD,
};
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{
    ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArgs, OperatorSpelling,
};
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::operators::interface::OperatorsServicePort;
use crate::parsers::interface::ParsersServicePort;
use crate::text_ops::interface::TextOpsServicePort;
use instrumentation::Instruments;
use ryo_operators::operands::types::CountedRows;
use ryo_operators::operands::types::ExistsMark;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::AsOfArguments;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::CyclesArguments;
use ryo_operators::operator_catalog::types::ExtendArguments;
use ryo_operators::operator_catalog::types::GroupCountArguments;
use ryo_operators::operator_catalog::types::GroupDigestArguments;
use ryo_operators::operator_catalog::types::GroupOrdinalArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::OrderArguments;
use ryo_operators::operator_catalog::types::OrderedDfsArguments;
use ryo_operators::operator_catalog::types::OrderedMatchArguments;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::RankArguments;
use ryo_operators::operator_catalog::types::RowsArguments;
use ryo_operators::operator_catalog::types::SetArguments;
use ryo_operators::operator_catalog::types::SharedRows;
use ryo_operators::operator_catalog::types::UnionArguments;
use ryo_operators::operator_catalog::types::WordsArguments;
use ryo_operators::operator_catalog::types::WorklistArguments;

/// Build typed operator calls and reject unconsumed arguments.
#[derive(Debug)]
pub(super) struct OperatorsService<A, P, T, I> {
    /// Read primitive values in written order.
    arguments: A,
    /// Decode structured operator values.
    parsers: P,
    /// Resolve span, text and tree transformations.
    text: T,
    /// The recorder selected by the composition root.
    instruments: I,
}

impl<A: ArgumentsServicePort, P: ParsersServicePort, T: TextOpsServicePort, I: Instruments>
    OperatorsService<A, P, T, I>
{
    /// Bind the selected collaborators and recorder for expansion.
    #[must_use = "The selected recorder is only used when the service runs."]
    pub(super) const fn new(arguments: A, parsers: P, text: T, instruments: I) -> Self {
        Self {
            arguments,
            parsers,
            text,
            instruments,
        }
    }

    /// Build group, order, literal, or word operator calls.
    fn build_group_or_literal_call(
        &self,
        given: &mut GivenArgs<'_>,
        op_name: OperatorName,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(match op_name {
            OperatorName::GroupCount => OperatorCall::GroupCount(GroupCountArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: self.arguments.take_columns(given, ArgKeyRef(ARG_KEYS))?.0,
                count: self.arguments.take_column(given, ArgKeyRef(ARG_COUNT))?,
                distinct: match self
                    .arguments
                    .take_optional_column(given, ArgKeyRef(ARG_DISTINCT))?
                {
                    OptionalColumn::Unwritten => CountedRows::Every,
                    OptionalColumn::Written(col) => CountedRows::Distinct(col),
                },
            }),
            OperatorName::GroupDigest => OperatorCall::GroupDigest(GroupDigestArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: self.arguments.take_columns(given, ArgKeyRef(ARG_KEYS))?.0,
                distinct: self.arguments.take_column(given, ArgKeyRef(ARG_DISTINCT))?,
                digest: self.arguments.take_column(given, ArgKeyRef(ARG_DIGEST))?,
                count: self.arguments.take_column(given, ArgKeyRef(ARG_COUNT))?,
            }),
            OperatorName::GroupMin => OperatorCall::GroupMin(self.parsers.take_group_order(given)?),
            OperatorName::GroupMax => OperatorCall::GroupMax(self.parsers.take_group_order(given)?),
            OperatorName::GroupOrdinal => OperatorCall::GroupOrdinal(GroupOrdinalArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: self.arguments.take_columns(given, ArgKeyRef(ARG_KEYS))?.0,
                order: self.arguments.take_column(given, ArgKeyRef(ARG_ORDER))?,
                output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            }),
            OperatorName::Order => OperatorCall::Order(OrderArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                keys: self.arguments.take_columns(given, ArgKeyRef(ARG_KEYS))?.0,
                by: self.parsers.take_order_by(given)?.0,
                position: self.arguments.take_column(given, ArgKeyRef(ARG_POSITION))?,
                rank: self.arguments.take_column(given, ArgKeyRef(ARG_RANK))?,
                step: self.arguments.take_column(given, ArgKeyRef(ARG_STEP))?,
            }),
            OperatorName::Project => OperatorCall::Project(ProjectArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                columns: self
                    .arguments
                    .take_columns(given, ArgKeyRef(ARG_COLUMNS))?
                    .0,
            }),
            OperatorName::Extend => OperatorCall::Extend(ExtendArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                values: self.parsers.take_extended_values(given)?.0,
            }),
            OperatorName::Rows => {
                let columns = self.arguments.take_columns(given, ArgKeyRef(ARG_COLUMNS))?;
                let rows = self.parsers.take_constant_rows(given, &columns)?;
                OperatorCall::Rows(SharedRows::from(RowsArguments {
                    rows: rows.0,
                    columns: columns.0,
                }))
            }
            OperatorName::Rank => OperatorCall::Rank(RankArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                column: self.arguments.take_column(given, ArgKeyRef(ARG_COLUMN))?,
                sets: self.arguments.take_constant(given, ArgKeyRef(ARG_SETS))?,
                output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            }),
            OperatorName::Words => OperatorCall::Words(WordsArguments {
                from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
                text: self.arguments.take_column(given, ArgKeyRef(ARG_TEXT))?,
                word: self.arguments.take_column(given, ArgKeyRef(ARG_WORD))?,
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
    /// Build an `as-of` operator call from consumed arguments.
    fn build_as_of(&self, given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
        Ok(OperatorCall::AsOf(AsOfArguments {
            left: self.arguments.take_step(given, ArgKeyRef(ARG_LEFT))?,
            right: self.arguments.take_step(given, ArgKeyRef(ARG_RIGHT))?,
            left_on: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_LEFT_ON))?
                .into(),
            right_on: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_RIGHT_ON))?
                .into(),
            left_order: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_LEFT_ORDER))?,
            right_order: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_RIGHT_ORDER))?,
            bound: self.parsers.take_bound(given)?,
            output: self.parsers.take_output_columns(given)?.into(),
        }))
    }

    /// Build an `ordered-match` operator call from consumed arguments.
    fn build_ordered_match(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
            left: self.arguments.take_step(given, ArgKeyRef(ARG_LEFT))?,
            right: self.arguments.take_step(given, ArgKeyRef(ARG_RIGHT))?,
            left_on: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_LEFT_ON))?
                .into(),
            right_on: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_RIGHT_ON))?
                .into(),
            left_order: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_LEFT_ORDER))?,
            right_order: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_RIGHT_ORDER))?,
            output: self.parsers.take_output_columns(given)?.into(),
        }))
    }

    /// Build an `ordered-dfs` operator call from consumed arguments.
    fn build_ordered_dfs(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OperatorCall, PlanLoweringError> {
        Ok(OperatorCall::OrderedDfs(OrderedDfsArguments {
            from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
            root: self.arguments.take_column(given, ArgKeyRef(ARG_ROOT))?,
            edges: self.arguments.take_step(given, ArgKeyRef(ARG_EDGES))?,
            source: self.arguments.take_column(given, ArgKeyRef(ARG_SOURCE))?,
            destination: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_DESTINATION))?,
            order: self.arguments.take_column(given, ArgKeyRef(ARG_ORDER))?,
            edge: self.arguments.take_column(given, ArgKeyRef(ARG_EDGE))?,
            keys: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_KEYS))?
                .into(),
            output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
        }))
    }

    /// Build `worklist` operator call from consumed arguments.
    fn build_worklist(&self, given: &mut GivenArgs<'_>) -> Result<OperatorCall, PlanLoweringError> {
        let keys: Vec<_> = match self.arguments.has_arg(given, ArgKeyRef(ARG_KEYS)) {
            GivenArgPresence::Present => self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_KEYS))?
                .into(),
            GivenArgPresence::Absent => Vec::new(),
        };
        Ok(OperatorCall::Worklist(WorklistArguments {
            from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
            edges: self.arguments.take_step(given, ArgKeyRef(ARG_EDGES))?,
            lattice: self.arguments.take_step(given, ArgKeyRef(ARG_LATTICE))?,
            root: self.arguments.take_column(given, ArgKeyRef(ARG_ROOT))?,
            state: self.arguments.take_column(given, ArgKeyRef(ARG_STATE))?,
            source: self.arguments.take_column(given, ArgKeyRef(ARG_SOURCE))?,
            destination: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_DESTINATION))?,
            order: self.arguments.take_column(given, ArgKeyRef(ARG_ORDER))?,
            before: self.arguments.take_column(given, ArgKeyRef(ARG_BEFORE))?,
            output: self.arguments.take_column(given, ArgKeyRef(ARG_OUTPUT))?,
            after: self.arguments.take_column(given, ArgKeyRef(ARG_AFTER))?,
            lower: self.arguments.take_column(given, ArgKeyRef(ARG_LOWER))?,
            upper: self.arguments.take_column(given, ArgKeyRef(ARG_UPPER))?,
            root_keys: keys.clone(),
            edge_keys: keys,
            written_inputs: StepInputs(given.written_inputs.clone()),
        }))
    }
}

impl<A: ArgumentsServicePort, P: ParsersServicePort, T: TextOpsServicePort, I: Instruments>
    OperatorsServicePort for OperatorsService<A, P, T, I>
{
    fn build_operator_call(
        &self,
        lookup: OperatorLookup,
        operator: OperatorSpelling<'_>,
        arguments: LoweredArgs,
        written_inputs: StepInputs,
    ) -> Result<OperatorCall, PlanLoweringError> {
        // Retain the clock recorded with existing captures across the source move.
        let point = POINT_BUILD_OPERATOR_CALL.into();
        self.instruments.measure(point, || {
            let mut given = GivenArgs {
                operator,
                arguments: arguments.into(),
                written_inputs: written_inputs.0,
            };
            let OperatorLookup::Named(op_name) = lookup else {
                return Err(unknown_operator(operator));
            };
            let call = match op_name {
                OperatorName::Union => OperatorCall::Union(UnionArguments {
                    left: self.arguments.take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: self.arguments.take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    extra: Vec::new(),
                }),
                OperatorName::Difference => OperatorCall::Difference(SetArguments {
                    left: self.arguments.take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: self.arguments.take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    written_inputs: StepInputs(given.written_inputs.clone()),
                }),
                OperatorName::Intersection => OperatorCall::Intersection(SetArguments {
                    left: self.arguments.take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: self.arguments.take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    written_inputs: StepInputs(given.written_inputs.clone()),
                }),
                OperatorName::Antijoin => OperatorCall::Antijoin(AntijoinArguments {
                    left: self.arguments.take_step(&mut given, ArgKeyRef(ARG_LEFT))?,
                    right: self.arguments.take_step(&mut given, ArgKeyRef(ARG_RIGHT))?,
                    left_on: self
                        .arguments
                        .take_columns(&mut given, ArgKeyRef(ARG_LEFT_ON))?
                        .into(),
                    right_on: self
                        .arguments
                        .take_columns(&mut given, ArgKeyRef(ARG_RIGHT_ON))?
                        .into(),
                }),
                OperatorName::AsOf => self.build_as_of(&mut given)?,
                OperatorName::OrderedMatch => self.build_ordered_match(&mut given)?,
                OperatorName::Axis => OperatorCall::Axis(AxisArguments {
                    from: self.arguments.take_step(&mut given, ArgKeyRef(ARG_FROM))?,
                    relation: self
                        .arguments
                        .take_step(&mut given, ArgKeyRef(ARG_RELATION))?,
                    direction: self.parsers.take_direction(&mut given)?,
                    domain: self
                        .arguments
                        .take_step(&mut given, ArgKeyRef(ARG_DOMAIN))?,
                    exists: ExistsMark::Unmarked,
                }),
                OperatorName::Closure => {
                    OperatorCall::Closure(self.parsers.take_edges(&mut given)?)
                }
                OperatorName::Follow => OperatorCall::Follow(self.parsers.take_edges(&mut given)?),
                OperatorName::Cycles => OperatorCall::Cycles(CyclesArguments {
                    edges: self.arguments.take_step(&mut given, ArgKeyRef(ARG_EDGES))?,
                    source: self
                        .arguments
                        .take_column(&mut given, ArgKeyRef(ARG_SOURCE))?,
                    destination: self
                        .arguments
                        .take_column(&mut given, ArgKeyRef(ARG_DESTINATION))?,
                }),
                OperatorName::OrderedDfs => self.build_ordered_dfs(&mut given)?,
                OperatorName::Worklist => self.build_worklist(&mut given)?,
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
                return Err(self.arguments.arg_err(&given, ArgKeyRef(&extra.name.0)));
            }
            Ok(call)
        })
    }
}
/// Build an unknown-operator refusal for `operator`.
fn unknown_operator(operator: OperatorSpelling<'_>) -> PlanLoweringError {
    PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(operator.0.to_owned()),
        argument: WrittenText::from(operator.0.to_owned()),
    }
}
