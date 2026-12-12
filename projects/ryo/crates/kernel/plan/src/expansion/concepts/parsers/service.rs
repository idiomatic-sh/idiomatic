//! Structured call-argument parsers for domain operator arguments.

use crate::expansion::concepts::arguments::service::{
    arg_err, as_text, has_arg, take_column, take_columns, take_constant, take_step, take_text,
};
use crate::expansion::concepts::state::types::{ArgKeyRef, GivenArgPresence, GivenArgs};
use crate::expansion::constants::{
    ARG_BOUND, ARG_BY, ARG_CAPTURE_TEXTS, ARG_DESTINATION, ARG_DIRECTION, ARG_EDGES, ARG_FROM,
    ARG_KEYS, ARG_LEFT, ARG_ORDER, ARG_OUTPUT, ARG_RIGHT, ARG_SOURCE, ARG_VALUES, BOUND_AFTER,
    BOUND_AT_OR_AFTER, BOUND_AT_OR_BEFORE, BOUND_BEFORE, DIR_ANCESTOR, DIR_CHILD, DIR_DEEP,
    DIR_DESCENDANT, DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING, DIR_PARENT, DIR_PREVIOUS_SIBLING,
    ORDER_NATURAL, ORDER_NATURAL_FOLDED, ORDER_NUMBER, ORDER_TEXT, SORT_ASC, SORT_DESC,
};
use crate::lower::types::PlanLoweringError;
use instrumentation::Instruments;
use ryo_operators::{
    AsOfBound, CapturedText, ConstantRow, Direction, EdgeArguments, EdgeKeys, ExtendedValue,
    GroupOrderArguments, OrderComparison, OrderKind, OutputColumn, PlanConstant, Side,
    SortDirection,
};
use ryo_table::ColumnName;

/// Take an axis `direction` argument.
pub(crate) fn take_direction(given: &mut GivenArgs<'_>) -> Result<Direction, PlanLoweringError> {
    let text = take_text(given, ArgKeyRef(ARG_DIRECTION))?;
    Ok(match text.as_ref() {
        DIR_PARENT => Direction::Parent,
        DIR_CHILD => Direction::Child,
        DIR_ANCESTOR => Direction::Ancestor,
        DIR_DESCENDANT => Direction::Descendant,
        DIR_NEAREST_ANCESTOR => Direction::NearestAncestor,
        DIR_DEEP => Direction::Deep,
        DIR_PREVIOUS_SIBLING => Direction::PreviousSibling,
        DIR_NEXT_SIBLING => Direction::NextSibling,
        _ => return Err(arg_err(given, ArgKeyRef(ARG_DIRECTION))),
    })
}

/// Take an `as-of` `bound` argument.
pub(crate) fn take_bound(given: &mut GivenArgs<'_>) -> Result<AsOfBound, PlanLoweringError> {
    let text = take_text(given, ArgKeyRef(ARG_BOUND))?;
    Ok(match text.as_ref() {
        BOUND_AT_OR_BEFORE => AsOfBound::AtOrBefore,
        BOUND_BEFORE => AsOfBound::Before,
        BOUND_AT_OR_AFTER => AsOfBound::AtOrAfter,
        BOUND_AFTER => AsOfBound::After,
        _ => return Err(arg_err(given, ArgKeyRef(ARG_BOUND))),
    })
}

/// Take an ordered join's `output` map (`{out: [side, col], ...}`).
pub(crate) fn take_output_columns(
    given: &mut GivenArgs<'_>,
) -> Result<Vec<OutputColumn>, PlanLoweringError> {
    let PlanConstant::Map(entries) = take_constant(given, ArgKeyRef(ARG_OUTPUT))? else {
        return Err(arg_err(given, ArgKeyRef(ARG_OUTPUT)));
    };
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let PlanConstant::List(items) = entry.value else {
            return Err(arg_err(given, ArgKeyRef(ARG_OUTPUT)));
        };
        let [PlanConstant::Text(side), PlanConstant::Text(col)] = items.as_slice() else {
            return Err(arg_err(given, ArgKeyRef(ARG_OUTPUT)));
        };
        let side = match side.as_ref() {
            ARG_LEFT => Side::Left,
            ARG_RIGHT => Side::Right,
            _ => return Err(arg_err(given, ArgKeyRef(ARG_OUTPUT))),
        };
        out.push(OutputColumn {
            name: ColumnName::from(String::from(entry.key)),
            side,
            column: ColumnName::from(col.as_ref().to_owned()),
        });
    }
    Ok(out)
}

/// Take `extend`'s `values` map.
pub(crate) fn take_extended_values(
    given: &mut GivenArgs<'_>,
) -> Result<Vec<ExtendedValue>, PlanLoweringError> {
    let PlanConstant::Map(entries) = take_constant(given, ArgKeyRef(ARG_VALUES))? else {
        return Err(arg_err(given, ArgKeyRef(ARG_VALUES)));
    };
    Ok(entries
        .into_iter()
        .map(|entry| ExtendedValue {
            name: ColumnName::from(String::from(entry.key)),
            value: entry.value,
        })
        .collect())
}

/// Decode named and positional rows in the requested column order.
#[derive(Debug)]
pub(crate) struct ConstantRows<I> {
    /// Shared with the expansion service.
    instruments: I,
}

impl<I: Instruments> ConstantRows<I> {
    /// Bind this operation to the selected instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Take `rows`'s `from` list of constant rows (either lists or column-keyed maps).
    pub(crate) fn take_constant_rows(
        &self,
        given: &mut GivenArgs<'_>,
        columns: &[ColumnName],
    ) -> Result<Vec<ConstantRow>, PlanLoweringError> {
        let point = concat!(module_path!(), stringify!(::take_constant_rows)).into();
        self.instruments.measure(point, || {
            let PlanConstant::List(rows) = take_constant(given, ArgKeyRef(ARG_FROM))? else {
                return Err(arg_err(given, ArgKeyRef(ARG_FROM)));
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
                                .ok_or_else(|| arg_err(given, ArgKeyRef(ARG_FROM)))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    PlanConstant::List(items) if items.len() == columns.len() => items
                        .into_iter()
                        .map(|item| {
                            as_text(item).ok_or_else(|| arg_err(given, ArgKeyRef(ARG_FROM)))
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    PlanConstant::List(_)
                    | PlanConstant::Text(_)
                    | PlanConstant::Number(_)
                    | PlanConstant::Absent => return Err(arg_err(given, ArgKeyRef(ARG_FROM))),
                };
                table.push(ConstantRow { cells });
            }
            Ok(table)
        })
    }
}

/// Take `closure` / `follow` edge arguments.
pub(crate) fn take_edges(given: &mut GivenArgs<'_>) -> Result<EdgeArguments, PlanLoweringError> {
    Ok(EdgeArguments {
        edges: take_step(given, ArgKeyRef(ARG_EDGES))?,
        source: take_column(given, ArgKeyRef(ARG_SOURCE))?,
        destination: take_column(given, ArgKeyRef(ARG_DESTINATION))?,
        keys: match has_arg(given, ArgKeyRef(ARG_KEYS)) {
            GivenArgPresence::Present => {
                EdgeKeys::Written(take_columns(given, ArgKeyRef(ARG_KEYS))?)
            }
            GivenArgPresence::Absent => EdgeKeys::Unwritten,
        },
    })
}

/// Take `group-min` / `group-max` arguments.
pub(crate) fn take_group_order(
    given: &mut GivenArgs<'_>,
) -> Result<GroupOrderArguments, PlanLoweringError> {
    Ok(GroupOrderArguments {
        from: take_step(given, ArgKeyRef(ARG_FROM))?,
        keys: take_columns(given, ArgKeyRef(ARG_KEYS))?,
        order: take_column(given, ArgKeyRef(ARG_ORDER))?,
    })
}

/// Take `order`'s `by` list of `[column, comparison, direction?]`.
pub(crate) fn take_order_by(
    given: &mut GivenArgs<'_>,
) -> Result<Vec<OrderComparison>, PlanLoweringError> {
    let PlanConstant::List(items) = take_constant(given, ArgKeyRef(ARG_BY))? else {
        return Err(arg_err(given, ArgKeyRef(ARG_BY)));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let PlanConstant::List(parts) = item else {
            return Err(arg_err(given, ArgKeyRef(ARG_BY)));
        };
        let [
            PlanConstant::Text(col),
            PlanConstant::Text(kind_text),
            rest @ ..,
        ] = parts.as_slice()
        else {
            return Err(arg_err(given, ArgKeyRef(ARG_BY)));
        };
        if rest.len() > 1 {
            return Err(arg_err(given, ArgKeyRef(ARG_BY)));
        }
        let kind = match kind_text.as_ref() {
            ORDER_NUMBER => OrderKind::Number,
            ORDER_TEXT => OrderKind::Text,
            ORDER_NATURAL => OrderKind::Natural,
            ORDER_NATURAL_FOLDED => OrderKind::NaturalFolded,
            _ => return Err(arg_err(given, ArgKeyRef(ARG_BY))),
        };
        let direction = match rest.first() {
            None => SortDirection::Ascending,
            Some(PlanConstant::Text(dir)) => match dir.as_ref() {
                SORT_ASC => SortDirection::Ascending,
                SORT_DESC => SortDirection::Descending,
                _ => return Err(arg_err(given, ArgKeyRef(ARG_BY))),
            },
            Some(_) => return Err(arg_err(given, ArgKeyRef(ARG_BY))),
        };
        out.push(OrderComparison {
            column: ColumnName::from(col.as_ref().to_owned()),
            kind,
            direction,
        });
    }
    Ok(out)
}

/// Take `source-matches`'s optional `capture-texts` map.
pub(crate) fn take_capture_texts(
    given: &mut GivenArgs<'_>,
) -> Result<Vec<CapturedText>, PlanLoweringError> {
    if has_arg(given, ArgKeyRef(ARG_CAPTURE_TEXTS)) == GivenArgPresence::Absent {
        return Ok(Vec::new());
    }
    let PlanConstant::Map(entries) = take_constant(given, ArgKeyRef(ARG_CAPTURE_TEXTS))? else {
        return Err(arg_err(given, ArgKeyRef(ARG_CAPTURE_TEXTS)));
    };
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let output =
            as_text(entry.value).ok_or_else(|| arg_err(given, ArgKeyRef(ARG_CAPTURE_TEXTS)))?;
        out.push(CapturedText {
            group: ColumnName::from(String::from(entry.key)),
            output: ColumnName::from(String::from(output)),
        });
    }
    Ok(out)
}
