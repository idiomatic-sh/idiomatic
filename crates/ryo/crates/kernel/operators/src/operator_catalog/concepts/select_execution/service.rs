//! Bind projected shapes, scan candidate rows, and recognize closure-seeded selects.
use crate::compare::types::{
    Comparator, ExpressionColumn, Function, PlanConstant, PlanExpression, PlanNumber, Scalar,
    SourceAlias,
};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, ProjectedColumn, SelectArguments, Selection,
};
use crate::operator_catalog::concepts::arguments::types::{CountMark, ProbeMark, SelectedColumns};
use crate::operator_catalog::concepts::columns::service::field;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    CellKind, ColumnNumber, ColumnRead as _, Count, RowCount, RowHit, RowNumber, Shape, TableRead,
    table::service::columns,
};

/// Whether a two-source indexed equijoin drives from source 0 or source 1.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairDirection {
    /// Source 0 drives source 1.
    Forward,
    /// Source 1 drives source 0.
    Reversed,
}

/// Whether a hit short-circuits the inner partner loop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeMode {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop scanning the partner for the current driving row after the first hit.
    StopOnFirst,
}

/// Lifecycle state of the cartesian odometer scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanPhase {
    /// Before yielding the initial zero tuple.
    Initial,
    /// Advancing the odometer on subsequent steps.
    Advancing,
    /// All combinations have been yielded.
    Exhausted,
}

/// Stateful candidate row scanner shared by select execution and tests without requiring callbacks.
pub(crate) enum CandidateScan<'a, S: TableRead> {
    /// Indexed literal lookup on a single source.
    Literal {
        /// Matching row ordinals from the postings index.
        rows: &'a [RowNumber],
        /// Next unread position in `rows`.
        index: Count,
        /// One-element row tuple yielded by reference.
        current: [RowNumber; 1],
    },
    /// Indexed equijoin over two sources.
    Pair {
        /// Driving table cursor for the join key column.
        driving_key: S::Cursor<'a>,
        /// Partner table queried by key postings.
        partner: &'a S,
        /// Key column on the partner side.
        partner_column: ColumnNumber,
        /// Driving side order.
        direction: PairDirection,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Next driving row ordinal to open.
        driver_row: RowNumber,
        /// Total number of driving rows.
        driver_len: RowCount,
        /// Active partner postings for the current driving row.
        partner_rows: &'a [RowNumber],
        /// Next unread position in `partner_rows`.
        partner_index: Count,
        /// Two-element row tuple yielded by reference.
        current: [RowNumber; 2],
    },
    /// Cartesian odometer scan over arbitrary inputs.
    All {
        /// Input readers in source order.
        inputs: &'a [S],
        /// Iteration order with probed partner placed innermost.
        order: Vec<Count>,
        /// Short-circuit policy for probed joins.
        probe_mode: ProbeMode,
        /// Current row tuple yielded by reference.
        current: Vec<RowNumber>,
        /// Odometer lifecycle state.
        phase: ScanPhase,
    },
}

/// Open a candidate scanner for the bound predicate and probe policy.
pub(crate) fn open_candidates<'a, S>(
    candidates: Candidates,
    probe: &ProbeMark,
    inputs: &'a [S],
) -> Result<CandidateScan<'a, S>, OperatorFault>
where
    S: TableRead,
{
    let mut order = (0..inputs.len()).map(Count::from).collect::<Vec<_>>();
    let probe_mode =
        if let ([first, second], ProbeMark::Probed(index)) = (order.as_mut_slice(), probe) {
            match usize::from(*index) {
                0 => {
                    std::mem::swap(first, second);
                    ProbeMode::StopOnFirst
                }
                1 => ProbeMode::StopOnFirst,
                _ => ProbeMode::Exhaustive,
            }
        } else {
            ProbeMode::Exhaustive
        };
    match candidates {
        Candidates::Literal { column, key } => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            Ok(CandidateScan::Literal {
                rows: source.rows_of(column, key).0,
                index: Count::from(0),
                current: [RowNumber::from(0)],
            })
        }
        Candidates::Pair { left, right } => {
            let [lhs, rhs] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let direction = if matches!(order.as_slice(), [first, second] if usize::from(*first) == 1 && usize::from(*second) == 0)
            {
                PairDirection::Reversed
            } else {
                PairDirection::Forward
            };
            let (driver, partner, driving_column, partner_column) = match direction {
                PairDirection::Reversed => (rhs, lhs, right, left),
                PairDirection::Forward => (lhs, rhs, left, right),
            };
            let _checked = u32::try_from(usize::from(driver.rows()))
                .map_err(|_overflow| OperatorFault::ShapeMismatch)?;
            Ok(CandidateScan::Pair {
                driving_key: driver.column(driving_column),
                partner,
                partner_column,
                direction,
                probe_mode,
                driver_row: RowNumber::from(0),
                driver_len: driver.rows(),
                partner_rows: &[],
                partner_index: Count::from(0),
                current: [RowNumber::from(0); 2],
            })
        }
        Candidates::All => Ok(CandidateScan::All {
            inputs,
            order,
            probe_mode,
            current: vec![RowNumber::from(0); inputs.len()],
            phase: ScanPhase::Initial,
        }),
    }
}

/// Advance to the next candidate tuple, honoring probed early-break on `RowHit::Hit`.
pub(crate) fn next_candidate<'s, S>(
    scan: &'s mut CandidateScan<'_, S>,
    previous_hit: RowHit,
) -> Result<Option<&'s [RowNumber]>, OperatorFault>
where
    S: TableRead,
{
    match scan {
        CandidateScan::Literal {
            rows,
            index,
            current,
        } => {
            let offset = usize::from(*index);
            let Some(&at) = rows.get(offset) else {
                return Ok(None);
            };
            *index = Count::from(offset + 1);
            current[0] = at;
            Ok(Some(current.as_slice()))
        }
        CandidateScan::Pair {
            driving_key,
            partner,
            partner_column,
            direction,
            probe_mode,
            driver_row,
            driver_len,
            partner_rows,
            partner_index,
            current,
        } => {
            if *probe_mode == ProbeMode::StopOnFirst && previous_hit == RowHit::Hit {
                *partner_index = Count::from(partner_rows.len());
            }
            let limit = usize::from(*driver_len);
            loop {
                let offset = usize::from(*partner_index);
                if let Some(&other) = partner_rows.get(offset) {
                    *partner_index = Count::from(offset + 1);
                    let at = RowNumber::from(u32::from(*driver_row) - 1);
                    *current = match direction {
                        PairDirection::Reversed => [other, at],
                        PairDirection::Forward => [at, other],
                    };
                    return Ok(Some(current.as_slice()));
                }
                let mut found = false;
                while usize::try_from(u32::from(*driver_row)).unwrap_or(usize::MAX) < limit {
                    let at = *driver_row;
                    *driver_row = RowNumber::from(u32::from(at) + 1);
                    let key = driving_key.at(at);
                    if u64::from(key) == u64::MAX {
                        continue;
                    }
                    let rows = partner.rows_of(*partner_column, key).0;
                    if !rows.is_empty() {
                        *partner_rows = rows;
                        *partner_index = Count::from(0);
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Ok(None);
                }
            }
        }
        CandidateScan::All {
            inputs,
            order,
            probe_mode,
            current,
            phase,
        } => advance_all(inputs, order, *probe_mode, current, phase, previous_hit),
    }
}

/// Advance a Cartesian product scan over all sources.
fn advance_all<'s, S>(
    inputs: &[S],
    order: &[Count],
    probe_mode: ProbeMode,
    current: &'s mut Vec<RowNumber>,
    phase: &mut ScanPhase,
    previous_hit: RowHit,
) -> Result<Option<&'s [RowNumber]>, OperatorFault>
where
    S: TableRead,
{
    match *phase {
        ScanPhase::Exhausted => return Ok(None),
        ScanPhase::Initial => {
            *phase = ScanPhase::Advancing;
            return Ok(Some(current.as_slice()));
        }
        ScanPhase::Advancing => {}
    }
    let hit = previous_hit == RowHit::Hit;
    let mut advanced = false;
    for (depth, index) in order.iter().enumerate().rev() {
        let slot = usize::from(*index);
        let position = current.get_mut(slot).ok_or(OperatorFault::MissingInput)?;
        let source = inputs.get(slot).ok_or(OperatorFault::MissingInput)?;
        if !(probe_mode == ProbeMode::StopOnFirst && hit && depth == 1)
            && let Some(following) = u32::from(*position).checked_add(1)
            && usize::try_from(following).is_ok_and(|offset| offset < usize::from(source.rows()))
        {
            *position = following.into();
            advanced = true;
            break;
        }
        *position = 0.into();
    }
    if !advanced {
        *phase = ScanPhase::Exhausted;
        return Ok(None);
    }
    Ok(Some(current.as_slice()))
}

/// A direct column list joined to a closure origin with an optional destination equality.
pub(crate) struct SeedProjection<'selection> {
    /// Caller-side column supplying the closure root.
    key: ColumnNumber,
    /// Optional driving column compared with the reached destination.
    residual: Option<ColumnNumber>,
    /// Every term was verified to be a direct column when this projection was constructed.
    terms: &'selection [Scalar],
}

/// Read the driving root column of a seed projection.
pub(crate) fn seed_key(projection: &SeedProjection<'_>) -> ColumnNumber {
    projection.key
}

/// Read the optional residual destination column of a seed projection.
pub(crate) fn seed_residual(projection: &SeedProjection<'_>) -> Option<ColumnNumber> {
    projection.residual
}

/// Read the projected column terms of a seed projection.
pub(crate) fn seed_terms<'selection>(
    projection: &SeedProjection<'selection>,
) -> &'selection [Scalar] {
    projection.terms
}

/// A seed lookup can supply this select directly when the only predicate is a join to
/// the unpartitioned closure's origin and every requested output is a column.
pub(crate) fn seed_projection<'a>(
    selection: &'a Selection,
    arguments: &SelectArguments,
) -> Option<SeedProjection<'a>> {
    if !matches!(arguments.probe, ProbeMark::Unmarked)
        || !matches!(arguments.count, CountMark::Unmarked)
        || !selection
            .values
            .iter()
            .all(|value| matches!(value, Scalar::Column(..)))
    {
        return None;
    }
    let (key, residual) = if let Scalar::And(first, second) = &selection.condition {
        let one = equality_columns(first)?;
        let two = equality_columns(second)?;
        match (u32::from(one.closure), u32::from(two.closure)) {
            (0, 1) => (one.driver, Some(two.driver)),
            (1, 0) => (two.driver, Some(one.driver)),
            _ => return None,
        }
    } else {
        let pair = equality_columns(&selection.condition)?;
        if u32::from(pair.closure) != 0 {
            return None;
        }
        (pair.driver, None)
    };
    Some(SeedProjection {
        key,
        residual,
        terms: &selection.values,
    })
}

/// The two sides of one equality against the closure.
struct SeedEquality {
    /// Column read from a driving row.
    driver: ColumnNumber,
    /// Source or destination endpoint in the closure.
    closure: ColumnNumber,
}

/// Two literal column operands compare by their stored words only when their kinds agree.
fn equality_columns(predicate: &Scalar) -> Option<SeedEquality> {
    if !matches!(predicate, Scalar::Compare(Comparator::Equal, _, _)) {
        return None;
    }
    match candidates(predicate, 2.into()) {
        Candidates::Pair { left, right } => Some(SeedEquality {
            driver: left,
            closure: right,
        }),
        Candidates::All | Candidates::Literal { .. } => None,
    }
}

/// Bind the shape of a projection against ordered sources and aliases.
pub(crate) fn projected(
    select: &SelectArguments,
    inputs: &[&Shape],
) -> Result<Shape, OperatorFault> {
    if inputs.len() != select.sources.len() {
        return Err(OperatorFault::MissingInput);
    }
    let sources = select.sources.iter().zip(inputs);
    let bind_column = |reference: &ExpressionColumn| {
        let mut matched_source = None;
        for (source, shape) in sources.clone() {
            if !matches!(reference.alias, SourceAlias::Unwritten)
                && reference.alias != source.alias
                && !(inputs.len() == 1 && matches!(source.alias, SourceAlias::Unwritten))
            {
                continue;
            }
            matched_source = Some(*shape);
            if let Some(column) = columns(shape)
                .iter()
                .find(|column| column.name == reference.column)
            {
                return Ok(column.kind);
            }
        }
        if matches!(reference.alias, SourceAlias::Unwritten) {
            return Ok(CellKind::Symbol);
        }
        Err(match matched_source {
            Some(shape) => OperatorFault::NoColumnNamed {
                name: reference.column.clone(),
                shape: shape.clone(),
            },
            None => OperatorFault::MissingInput,
        })
    };
    let projection = match &select.columns {
        SelectedColumns::All => {
            let mut output = Vec::new();
            for column in inputs.iter().flat_map(|shape| columns(shape)) {
                if !output
                    .iter()
                    .any(|prior: &ryo_table::ShapeColumn| prior.name == column.name)
                {
                    output.push(column.clone());
                }
            }
            output
        }
        SelectedColumns::Items(selected) => selected
            .as_ref()
            .0
            .iter()
            .map(|item| {
                let kind = match &item.value {
                    PlanExpression::Column(reference) => bind_column(reference)?,
                    PlanExpression::Number(PlanNumber::Whole(_)) => CellKind::Number,
                    PlanExpression::Literal(PlanConstant::Text(_)) => CellKind::Symbol,
                    PlanExpression::Literal(_) | PlanExpression::Number(_) => {
                        return Err(OperatorFault::WrongBinding);
                    }
                    PlanExpression::Call(call) => {
                        match (call.function, call.arguments.as_slice()) {
                            (Function::IntegerSuccessor, _)
                            | (
                                Function::Matches,
                                [_, PlanExpression::Literal(PlanConstant::Text(_))],
                            )
                            | (
                                Function::GlobAny,
                                [
                                    _,
                                    PlanExpression::Literal(PlanConstant::Text(_))
                                    | PlanExpression::List(_),
                                ],
                            ) => CellKind::Flag,
                            _ => CellKind::Symbol,
                        }
                    }
                    PlanExpression::And(_)
                    | PlanExpression::Compare(_)
                    | PlanExpression::In(_)
                    | PlanExpression::List(_)
                    | PlanExpression::Not(_)
                    | PlanExpression::NotIn(_)
                    | PlanExpression::Or(_) => CellKind::Flag,
                };
                Ok(field(&item.name, kind))
            })
            .collect::<Result<_, OperatorFault>>()?,
    };
    Ok(Shape::from(projection))
}

/// Choose a row source from the bound predicate.
pub(crate) fn candidates(condition: &Scalar, sources: Count) -> Candidates {
    let mut first = condition;
    while let Scalar::And(left, _) = first {
        first = left;
    }
    let Scalar::Compare(Comparator::Equal, lhs, rhs) = first else {
        return Candidates::All;
    };
    for (first_operand, second_operand) in
        [(lhs.as_ref(), rhs.as_ref()), (rhs.as_ref(), lhs.as_ref())]
    {
        match (usize::from(sources), first_operand, second_operand) {
            (
                1,
                Scalar::Column(source, column, CellKind::Symbol),
                Scalar::Value(CellKind::Symbol, key),
            ) if usize::from(*source) == 0 => {
                return Candidates::Literal {
                    column: *column,
                    key: *key,
                };
            }
            (2, Scalar::Column(lsrc, left, left_term), Scalar::Column(rsrc, right, right_term))
                if usize::from(*lsrc) == 0
                    && usize::from(*rsrc) == 1
                    && left_term == right_term =>
            {
                return Candidates::Pair {
                    left: *left,
                    right: *right,
                };
            }
            _ => {}
        }
    }
    Candidates::All
}

/// Source and column ordinals of a direct projection term.
pub(crate) fn projected_column(value: &Scalar) -> Option<ProjectedColumn> {
    if let Scalar::Column(source, column, _) = value {
        Some(ProjectedColumn {
            source: *source,
            column: *column,
        })
    } else {
        None
    }
}
