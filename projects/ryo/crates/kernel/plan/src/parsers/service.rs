//! Decode structured operator arguments from primitive values.

use super::constants::POINT_TAKE_CONSTANT_ROWS;
use super::types::{ConstantRows, ExtendedValues, OrderComparisons, OutputColumns};
use crate::arguments::constants::{
    ARG_BOUND, ARG_BY, ARG_CAPTURE_TEXTS, ARG_DESTINATION, ARG_DIRECTION, ARG_EDGES, ARG_FROM,
    ARG_KEYS, ARG_LEFT, ARG_ORDER, ARG_OUTPUT, ARG_RIGHT, ARG_SOURCE, ARG_VALUES, BOUND_AFTER,
    BOUND_AT_OR_AFTER, BOUND_AT_OR_BEFORE, BOUND_BEFORE, DIR_ANCESTOR, DIR_CHILD, DIR_DEEP,
    DIR_DESCENDANT, DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING, DIR_PARENT, DIR_PREVIOUS_SIBLING,
    ORDER_NATURAL, ORDER_NATURAL_FOLDED, ORDER_NUMBER, ORDER_TEXT, SORT_ASC, SORT_DESC,
};
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{ArgKeyRef, GivenArgPresence, GivenArgs};
use crate::captures::interface::CapturesServicePort;
use crate::captures::types::CapturedTexts;
use crate::lower::errors::PlanLoweringError;
use crate::parsers::interface::ParsersServicePort;
use instrumentation::Instruments;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operands::types::CapturedText;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::EdgeKeys;
use ryo_operators::operands::types::ExtendedValue;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OrderKind;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::operands::types::Side;
use ryo_operators::operands::types::SortDirection;
use ryo_operators::operator_catalog::types::EdgeArguments;
use ryo_operators::operator_catalog::types::GroupOrderArguments;
use ryo_table::table::types::ColumnName;

/// Decode structured operator arguments from primitive values.
#[derive(Clone, Debug)]
pub(super) struct ParsersService<A, I> {
    /// Read primitive values in written order.
    arguments: A,
    /// The recorder selected by the composition root.
    instruments: I,
}

impl<A: ArgumentsServicePort, I: Instruments> ParsersService<A, I> {
    /// Bind the selected collaborators and recorder for expansion.
    #[must_use = "The selected recorder is only used when the service runs."]
    pub(super) const fn new(arguments: A, instruments: I) -> Self {
        Self {
            arguments,
            instruments,
        }
    }
}

impl<A: ArgumentsServicePort, I: Instruments> ParsersServicePort for ParsersService<A, I> {
    fn take_direction(&self, given: &mut GivenArgs<'_>) -> Result<Direction, PlanLoweringError> {
        let text = self.arguments.take_text(given, ArgKeyRef(ARG_DIRECTION))?;
        Ok(match text.as_ref() {
            DIR_PARENT => Direction::Parent,
            DIR_CHILD => Direction::Child,
            DIR_ANCESTOR => Direction::Ancestor,
            DIR_DESCENDANT => Direction::Descendant,
            DIR_NEAREST_ANCESTOR => Direction::NearestAncestor,
            DIR_DEEP => Direction::Deep,
            DIR_PREVIOUS_SIBLING => Direction::PreviousSibling,
            DIR_NEXT_SIBLING => Direction::NextSibling,
            _ => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_DIRECTION))),
        })
    }
    fn take_bound(&self, given: &mut GivenArgs<'_>) -> Result<AsOfBound, PlanLoweringError> {
        let text = self.arguments.take_text(given, ArgKeyRef(ARG_BOUND))?;
        Ok(match text.as_ref() {
            BOUND_AT_OR_BEFORE => AsOfBound::AtOrBefore,
            BOUND_BEFORE => AsOfBound::Before,
            BOUND_AT_OR_AFTER => AsOfBound::AtOrAfter,
            BOUND_AFTER => AsOfBound::After,
            _ => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BOUND))),
        })
    }
    fn take_output_columns(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OutputColumns, PlanLoweringError> {
        let PlanConstant::Map(entries) =
            self.arguments.take_constant(given, ArgKeyRef(ARG_OUTPUT))?
        else {
            return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_OUTPUT)));
        };
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            let PlanConstant::List(items) = entry.value else {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_OUTPUT)));
            };
            let [PlanConstant::Text(side), PlanConstant::Text(col)] = items.as_slice() else {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_OUTPUT)));
            };
            let side = match side.as_ref() {
                ARG_LEFT => Side::Left,
                ARG_RIGHT => Side::Right,
                _ => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_OUTPUT))),
            };
            out.push(OutputColumn {
                name: ColumnName::from(String::from(entry.key)),
                side,
                column: ColumnName::from(col.as_ref().to_owned()),
            });
        }
        Ok(OutputColumns(out))
    }
    fn take_extended_values(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<ExtendedValues, PlanLoweringError> {
        let PlanConstant::Map(entries) =
            self.arguments.take_constant(given, ArgKeyRef(ARG_VALUES))?
        else {
            return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_VALUES)));
        };
        Ok(entries
            .into_iter()
            .map(|entry| ExtendedValue {
                name: ColumnName::from(String::from(entry.key)),
                value: entry.value,
            })
            .collect())
    }
    fn take_constant_rows(
        &self,
        given: &mut GivenArgs<'_>,
        columns: &[ColumnName],
    ) -> Result<ConstantRows, PlanLoweringError> {
        // Retain the clock recorded with existing captures across the source move.
        let point = POINT_TAKE_CONSTANT_ROWS.into();
        self.instruments.measure(point, || {
            let PlanConstant::List(rows) =
                self.arguments.take_constant(given, ArgKeyRef(ARG_FROM))?
            else {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_FROM)));
            };
            let mut table = Vec::with_capacity(rows.len());
            for row in rows {
                let cells = match row {
                    PlanConstant::Map(entries) => columns
                        .iter()
                        .map(|col| {
                            entries
                                .iter()
                                .find(|entry| entry.key.as_ref() == col.as_ref())
                                .and_then(|entry| match &entry.value {
                                    PlanConstant::Text(text) => Some(text.clone()),
                                    PlanConstant::Number(_)
                                    | PlanConstant::List(_)
                                    | PlanConstant::Map(_)
                                    | PlanConstant::Absent => None,
                                })
                                .ok_or_else(|| self.arguments.arg_err(given, ArgKeyRef(ARG_FROM)))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    PlanConstant::List(items) if items.len() == columns.len() => items
                        .into_iter()
                        .map(|item| {
                            self.arguments
                                .require_text(given, ArgKeyRef(ARG_FROM), item)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    PlanConstant::List(_)
                    | PlanConstant::Text(_)
                    | PlanConstant::Number(_)
                    | PlanConstant::Absent => {
                        return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_FROM)));
                    }
                };
                table.push(ConstantRow { cells });
            }
            Ok(ConstantRows(table))
        })
    }
    fn take_edges(&self, given: &mut GivenArgs<'_>) -> Result<EdgeArguments, PlanLoweringError> {
        Ok(EdgeArguments {
            edges: self.arguments.take_step(given, ArgKeyRef(ARG_EDGES))?,
            source: self.arguments.take_column(given, ArgKeyRef(ARG_SOURCE))?,
            destination: self
                .arguments
                .take_column(given, ArgKeyRef(ARG_DESTINATION))?,
            keys: match self.arguments.has_arg(given, ArgKeyRef(ARG_KEYS)) {
                GivenArgPresence::Present => EdgeKeys::Written(
                    self.arguments
                        .take_columns(given, ArgKeyRef(ARG_KEYS))?
                        .into(),
                ),
                GivenArgPresence::Absent => EdgeKeys::Unwritten,
            },
        })
    }
    fn take_group_order(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<GroupOrderArguments, PlanLoweringError> {
        Ok(GroupOrderArguments {
            from: self.arguments.take_step(given, ArgKeyRef(ARG_FROM))?,
            keys: self
                .arguments
                .take_columns(given, ArgKeyRef(ARG_KEYS))?
                .into(),
            order: self.arguments.take_column(given, ArgKeyRef(ARG_ORDER))?,
        })
    }
    fn take_order_by(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<OrderComparisons, PlanLoweringError> {
        let PlanConstant::List(items) = self.arguments.take_constant(given, ArgKeyRef(ARG_BY))?
        else {
            return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY)));
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let PlanConstant::List(parts) = item else {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY)));
            };
            let [
                PlanConstant::Text(col),
                PlanConstant::Text(kind_text),
                rest @ ..,
            ] = parts.as_slice()
            else {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY)));
            };
            if rest.len() > 1 {
                return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY)));
            }
            let kind = match kind_text.as_ref() {
                ORDER_NUMBER => OrderKind::Number,
                ORDER_TEXT => OrderKind::Text,
                ORDER_NATURAL => OrderKind::Natural,
                ORDER_NATURAL_FOLDED => OrderKind::NaturalFolded,
                _ => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY))),
            };
            let direction = match rest.first() {
                None => SortDirection::Ascending,
                Some(PlanConstant::Text(dir)) => match dir.as_ref() {
                    SORT_ASC => SortDirection::Ascending,
                    SORT_DESC => SortDirection::Descending,
                    _ => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY))),
                },
                Some(_) => return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_BY))),
            };
            out.push(OrderComparison {
                column: ColumnName::from(col.as_ref().to_owned()),
                kind,
                direction,
            });
        }
        Ok(OrderComparisons(out))
    }
}

impl<A: ArgumentsServicePort, I: Instruments> CapturesServicePort for ParsersService<A, I> {
    fn take_capture_texts(
        &self,
        given: &mut GivenArgs<'_>,
    ) -> Result<CapturedTexts, PlanLoweringError> {
        if self.arguments.has_arg(given, ArgKeyRef(ARG_CAPTURE_TEXTS)) == GivenArgPresence::Absent {
            return Ok(CapturedTexts::default());
        }
        let PlanConstant::Map(entries) = self
            .arguments
            .take_constant(given, ArgKeyRef(ARG_CAPTURE_TEXTS))?
        else {
            return Err(self.arguments.arg_err(given, ArgKeyRef(ARG_CAPTURE_TEXTS)));
        };
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            let output =
                self.arguments
                    .require_text(given, ArgKeyRef(ARG_CAPTURE_TEXTS), entry.value)?;
            out.push(CapturedText {
                group: ColumnName::from(String::from(entry.key)),
                output: ColumnName::from(String::from(output)),
            });
        }
        Ok(CapturedTexts(out))
    }
}
