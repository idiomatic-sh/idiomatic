//! Relation resolution, base steps, context tables, and observation step lowering.

use crate::expansion::concepts::state::service::push_step;
use crate::expansion::concepts::state::service::{
    col_num, lookup_step, relation_key_ref, step_binding,
};
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, PackExpander, ProgramScope, RelationKeyRef,
    ShapeSlot, StepBinding,
};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{
    ContextTable, PlanLoweringError, PlanRelation, RelationSource, RuleContext, WrittenText,
};
use crate::partition::types::BaseUse;
use ryo_operators::{
    ConstantRow, CountMark, ExpressionColumn, HostedNumber, LiteralText, ObservationBindingId,
    OperatorCall, OperatorCatalog, PlanExpression, ProbeMark, RelationInput, RowCondition,
    RowsArguments, SelectArguments, SelectItem, SelectSource, SelectedColumns, SharedRows,
    SourceAlias, StepNumber, UnionArguments,
};
use ryo_relations::{Catalog, NameRef, RelationLookup, RelationName};
use ryo_ryoql::check::service::{observation_binding_name_text, observation_name_text};
use ryo_ryoql::syntax::service::{step_spelling_text, word_text_text, written_literal_text};
use ryo_ryoql::{ArgumentValue, Attribution, QuerySpan};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

/// Catalog, declared, hosted, or bound observation descriptor resolved for a base name.
struct RelationDescriptor {
    /// Relation provenance recorded in `PlanRelation`.
    source: RelationSource,
    /// Base provenance recorded in `Steps.bases`.
    base_use: BaseUse,
    /// Admitted column shape of the relation.
    shape: Shape,
}

/// Resolved relation input index paired with its base provenance and admitted shape.
struct ResolvedRelation {
    /// Dense relation ordinal inside `PackExpander::relations`.
    input: RelationInput,
    /// Base provenance for partition analysis.
    base_use: BaseUse,
    /// Admitted output shape.
    shape: Shape,
}

/// Resolve a relation base name to either a context table `rows` step or a `Base(RelationInput)`.
pub(crate) fn lower_base<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    context: &RuleContext,
    relation_name: RelationKeyRef<'_>,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    if let Some(table) = context
        .tables
        .iter()
        .find(|table| table.relation.as_ref() == relation_name.0)
    {
        return lower_context_table(expander, table, origin, span);
    }
    let resolved = resolve_relation(expander, relation_name)?;
    push_step(
        expander,
        OperatorCall::Base(resolved.input),
        Some(resolved.base_use),
        Some(resolved.shape),
        origin,
        span,
    )
}

/// Lower a [`ContextTable`] into a constant [`OperatorCall::Rows`] step.
fn lower_context_table<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    table: &ContextTable,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let rows = table
        .entries
        .iter()
        .map(|entry| ConstantRow {
            cells: entry
                .0
                .iter()
                .map(|val| LiteralText::from(val.as_ref().to_owned()))
                .collect(),
        })
        .collect();
    let call = OperatorCall::Rows(SharedRows::from(RowsArguments {
        rows,
        columns: table.columns.clone(),
    }));
    push_step(expander, call, None, None, origin, span)
}

/// Resolve a relation name against catalog, declared, hosted, or bound observations.
fn resolve_relation<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    name: RelationKeyRef<'_>,
) -> Result<ResolvedRelation, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let descriptor = describe_relation(expander, name)?;
    let relation_key = RelationName::from(name.0.to_owned());
    let input = if let Some(&existing) = expander.relation_index.get(&relation_key) {
        existing
    } else {
        let next = RelationInput::from(u32::try_from(expander.relations.len()).unwrap_or(u32::MAX));
        expander.relations.push(PlanRelation {
            name: relation_key.clone(),
            source: descriptor.source,
            shape: descriptor.shape.clone(),
        });
        let _prev = expander.relation_index.insert(relation_key, next);
        next
    };
    Ok(ResolvedRelation {
        input,
        base_use: descriptor.base_use,
        shape: descriptor.shape,
    })
}

/// Look up relation provenance and column shape across catalog, declared, hosted, and bound sources.
fn describe_relation<C, O>(
    expander: &PackExpander<'_, C, O>,
    name: RelationKeyRef<'_>,
) -> Result<RelationDescriptor, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    if let RelationLookup::Found(rel) = expander.catalog.relation_named(NameRef::from(name.0)) {
        let columns: Vec<ShapeColumn> = expander
            .catalog
            .columns(rel)
            .iter()
            .map(|&col| {
                let col_name: &str = expander.catalog.column_name(col).into();
                ShapeColumn {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: expander.catalog.kind(col),
                }
            })
            .collect();
        return Ok(RelationDescriptor {
            source: RelationSource::Catalog(rel),
            base_use: BaseUse::Catalog {
                relation: rel,
                scope: expander.catalog.scope_of(rel),
                form: expander.catalog.fact_form(rel),
            },
            shape: Shape::from(columns),
        });
    }
    if let Some(decl) = expander
        .declared
        .iter()
        .find(|item| item.name.as_ref() == name.0)
    {
        return Ok(RelationDescriptor {
            source: RelationSource::Declared,
            base_use: BaseUse::Declared(decl.name.clone()),
            shape: decl.shape.clone(),
        });
    }
    if let Some((idx, host)) = expander
        .hosted
        .iter()
        .enumerate()
        .find(|(_, item)| item.name.as_ref() == name.0)
    {
        return Ok(describe_hosted(expander.catalog, ShapeSlot(idx), host));
    }
    if let Some((idx, obs)) = expander
        .bound_observations
        .iter()
        .enumerate()
        .find(|(_, item)| {
            let binding: &str = observation_binding_name_text(&item.name).into();
            binding == name.0
        })
    {
        let obs_id = ObservationBindingId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let columns: Vec<ShapeColumn> = obs
            .columns
            .iter()
            .map(|col| ShapeColumn {
                name: col.name.clone(),
                kind: col.kind,
            })
            .collect();
        return Ok(RelationDescriptor {
            source: RelationSource::Observation(obs_id),
            base_use: BaseUse::Observation(obs_id),
            shape: Shape::from(columns),
        });
    }
    Err(ExpandedFailure::Lowering(
        PlanLoweringError::RelationArgument(WrittenText::from(name.0.to_owned())),
    ))
}

/// Describe one hosted relation's provenance, file columns, and admitted shape.
fn describe_hosted<C>(
    catalog: &C,
    index: ShapeSlot,
    host: &ryo_relations::HostedRelation,
) -> RelationDescriptor
where
    C: Catalog,
{
    let host_num = HostedNumber::from(u32::try_from(index.0).unwrap_or(u32::MAX));
    let mut file_cols = Vec::new();
    let mut columns = Vec::with_capacity(host.columns.len());
    for (col_idx, col) in host.columns.iter().enumerate() {
        let kind = catalog.host_cell_kind(col.kind);
        if kind == CellKind::File {
            file_cols.push(col_num(ShapeSlot(col_idx)));
        }
        columns.push(ShapeColumn {
            name: ColumnName::from(col.name.as_ref().to_owned()),
            kind,
        });
    }
    RelationDescriptor {
        source: RelationSource::Hosted(host_num),
        base_use: BaseUse::Hosted {
            host: host_num,
            file_columns: file_cols.into_boxed_slice(),
        },
        shape: Shape::from(columns),
    }
}

/// Resolve a step name or a rule observation (union of surviving producer outputs).
pub(crate) fn lower_step_named<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'_>,
    context: &RuleContext,
    name: StepBinding<'_>,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    if let Ok(step) = lookup_step(scope, name) {
        return Ok(step);
    }
    if expander.bound_observations.iter().any(|item| {
        let binding: &str = observation_binding_name_text(&item.name).into();
        binding == name.0
    }) {
        return lower_base(expander, context, RelationKeyRef(name.0), origin, span);
    }
    if expander.observations_open == ObservationVisibility::Closed {
        return lookup_step(scope, name).map_err(ExpandedFailure::Lowering);
    }
    let Some(seen) = context.observations.iter().find(|obs| {
        let obs_name: &str = observation_name_text(&obs.name).into();
        obs_name == name.0
    }) else {
        return lookup_step(scope, name).map_err(ExpandedFailure::Lowering);
    };
    let mut united: Option<StepNumber> = None;
    for producer in &seen.producers {
        let key = ObservedOutputKey {
            rule: producer.rule,
            output: producer.output.clone(),
        };
        let Some(&output) = expander.observed.get(&key) else {
            continue;
        };
        let projected = producer_select(output, &seen.columns);
        let part = push_step(expander, projected, None, None, origin, span)?;
        united = Some(match united {
            None => part,
            Some(left) => {
                let call = OperatorCall::Union(UnionArguments { left, right: part });
                push_step(expander, call, None, None, origin, span)?
            }
        });
    }
    united.ok_or_else(|| {
        ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(WrittenText::from(
            name.0.to_owned(),
        )))
    })
}

/// Build the projection `Select` keeping an observation's declared columns from one producer output.
fn producer_select(output: StepNumber, columns: &[ColumnName]) -> OperatorCall {
    let items: Vec<SelectItem> = columns
        .iter()
        .map(|col| SelectItem {
            name: col.clone(),
            value: PlanExpression::Column(ExpressionColumn {
                column: col.clone(),
                alias: SourceAlias::Unwritten,
            }),
        })
        .collect();
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: output,
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(items.into()),
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Lower a relation-valued call argument (`"relation"`, bare word, or step name).
pub(crate) fn lower_relation_arg<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'_>,
    context: &RuleContext,
    value: &ArgumentValue,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    match value {
        ArgumentValue::Text(relation) => lower_base(
            expander,
            context,
            relation_key_ref(written_literal_text(relation)),
            origin,
            span,
        ),
        ArgumentValue::Word(word) => lower_step_named(
            expander,
            scope,
            context,
            step_binding(word_text_text(word)),
            origin,
            span,
        ),
        ArgumentValue::Step(name) => lower_step_named(
            expander,
            scope,
            context,
            step_binding(step_spelling_text(&name.0)),
            origin,
            span,
        ),
        ArgumentValue::Number(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => Err(ExpandedFailure::Lowering(
            PlanLoweringError::RelationArgument(WrittenText::from(format!("{value:?}"))),
        )),
    }
}
