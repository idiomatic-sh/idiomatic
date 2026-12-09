//! Bind projected shapes, scan candidate rows, and execute closure-seeded selects.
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
    CellKind, ColumnNumber, ColumnRead as _, RowNumber, Shape, TableRead, TableWrite as _,
    table::service::columns,
};

/// A probed relation contributes at most its first match for each retained driver row.
pub(crate) fn visit(
    candidates: Candidates,
    probe: &ProbeMark,
    inputs: &[impl TableRead],
    mut visit: impl FnMut(&[RowNumber]) -> Result<ryo_table::RowHit, OperatorFault>,
) -> Result<(), OperatorFault> {
    let mut order = (0..inputs.len()).collect::<Vec<_>>();
    let probed = if let ([first, second], ProbeMark::Probed(index)) = (order.as_mut_slice(), probe)
    {
        match usize::from(*index) {
            0 => {
                std::mem::swap(first, second);
                true
            }
            1 => true,
            _ => false,
        }
    } else {
        false
    };
    match candidates {
        Candidates::Literal { column, key } => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            for &at in source.rows_of(column, key).0 {
                let _matched = visit(&[at])?;
            }
            return Ok(());
        }
        Candidates::Pair { left, right } => {
            let [lhs, rhs] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let reversed = matches!(order.as_slice(), [1, 0]);
            let (driver, partner, driving_column, partner_column) = if reversed {
                (rhs, lhs, right, left)
            } else {
                (lhs, rhs, left, right)
            };
            let driving_key = driver.column(driving_column);
            for at in
                crate::operator_catalog::concepts::columns::service::row_numbers(driver.rows())?
            {
                let key = driving_key.at(at);
                if u64::from(key) == u64::MAX {
                    continue;
                }
                for &other in partner.rows_of(partner_column, key).0 {
                    let pair = if reversed { [other, at] } else { [at, other] };
                    if visit(&pair)? == ryo_table::RowHit::Hit && probed {
                        break;
                    }
                }
            }
            return Ok(());
        }
        Candidates::All => {}
    }
    let mut current = vec![RowNumber::from(0); inputs.len()];
    loop {
        let hit = visit(&current)? == ryo_table::RowHit::Hit;
        let mut next = false;
        for (depth, index) in order.iter().enumerate().rev() {
            let position = current.get_mut(*index).ok_or(OperatorFault::MissingInput)?;
            let source = inputs.get(*index).ok_or(OperatorFault::MissingInput)?;
            if !(probed && hit && depth == 1)
                && let Some(following) = u32::from(*position).checked_add(1)
                && usize::try_from(following)
                    .is_ok_and(|offset| offset < usize::from(source.rows()))
            {
                *position = following.into();
                next = true;
                break;
            }
            *position = 0.into();
        }
        if !next {
            break;
        }
    }
    Ok(())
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
/// Read from the current driver row or the closure endpoints already in the traversal.
enum ProjectedValue<C> {
    /// Borrowed once for the output column.
    Driver(C),
    /// The requested closure root.
    Origin,
    /// An endpoint discovered by the traversal.
    Destination,
}

/// Open the one driver cursor, or identify an endpoint provided directly by traversal.
fn bind_column<D>(driver: &D, term: ProjectedColumn) -> ProjectedValue<D::Cursor<'_>>
where
    D: ryo_table::TableColumns,
{
    if usize::from(term.source) == 0 {
        ProjectedValue::Driver(driver.column(term.column))
    } else if u32::from(term.column) == 0 {
        ProjectedValue::Origin
    } else {
        ProjectedValue::Destination
    }
}

/// Project each discovered destination immediately while the driving row and edge reader are lent.
pub(crate) fn seeded<S>(
    projection: &SeedProjection<'_>,
    driver: &impl ryo_table::TableColumns,
    columns: &crate::kernels::concepts::partitions::schema::GraphColumns<
        impl ryo_table::ColumnRead,
    >,
    scratch: &mut crate::kernels::schema::GraphScratch,
    store: &mut S,
    mut writer: S::Writer,
) -> Result<S::Table, OperatorFault>
where
    S: ryo_table::Tables,
{
    use ryo_table::TableFill as _;
    let mut fields = projection
        .terms
        .iter()
        .filter_map(projected_column)
        .map(|term| (writer.take(), bind_column(driver, term)))
        .collect::<Vec<_>>();
    let keys = driver.column(projection.key);
    let residuals = projection.residual.map(|column| driver.column(column));
    let walked = (|| {
        for number in
            crate::operator_catalog::concepts::columns::service::row_numbers(driver.rows())?
        {
            let origin = keys.at(number);
            if u64::from(origin) == u64::MAX {
                continue;
            }
            let residual = residuals.as_ref().map(|cursor| cursor.at(number));
            crate::operator_catalog::collections::operators::closure::item::reachable_from(
                scratch,
                columns,
                &[],
                origin,
                |reached| {
                    if residual.is_some_and(|key| key != reached || u64::from(key) == u64::MAX) {
                        return;
                    }
                    if fields.is_empty() {
                        writer.row(&[]);
                    }
                    for (field, source) in &mut fields {
                        let word = match source {
                            ProjectedValue::Driver(cursor) => cursor.at(number),
                            ProjectedValue::Origin => origin,
                            ProjectedValue::Destination => reached,
                        };
                        field.push(word);
                    }
                },
            )
            .map_err(crate::operator_catalog::collections::operators::closure::item::graph_fault)?;
        }
        Ok(())
    })();
    for (field, _) in fields {
        ryo_table::TableFill::column(&mut writer, field);
    }
    let table = writer.finish();
    match walked {
        Ok(()) => Ok(table),
        Err(fault) => {
            store.release(table);
            Err(fault)
        }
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
pub(crate) fn candidates(condition: &Scalar, sources: ryo_table::Count) -> Candidates {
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
