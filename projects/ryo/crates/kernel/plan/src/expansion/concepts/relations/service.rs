//! Pure relation lowering helpers: context table calls, declared/bound descriptions, and interning.

use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, PackExpander, RelationDescriptor, RelationKeyRef,
    ResolvedRelation, StepBinding, UnboundStepKind,
};
use crate::lower::types::{
    ContextObservation, ContextTable, PlanRelation, RelationSource, RuleContext,
};
use crate::partition::types::BaseUse;
use ryo_operators::{
    ConstantRow, CountMark, ExpressionColumn, LiteralText, ObservationBindingId, OperatorCall,
    PlanExpression, ProbeMark, RelationInput, RowCondition, RowsArguments, SelectArguments,
    SelectItem, SelectSource, SelectedColumns, SharedRows, SourceAlias, StepNumber,
};
use ryo_relations::RelationName;
use ryo_ryoql::check::service::{observation_binding_name_text, observation_name_text};
use ryo_table::{ColumnName, Shape, ShapeColumn};

/// Classify a step binding missing from local scope against bound and rule observations.
pub(crate) fn classify_unbound_step<'a>(
    expander: &PackExpander<'_>,
    context: &'a RuleContext,
    name: StepBinding<'_>,
) -> UnboundStepKind<'a> {
    if expander.bound_observations.iter().any(|item| {
        let binding: &str = observation_binding_name_text(&item.name).into();
        binding == name.0
    }) {
        return UnboundStepKind::BoundObservation;
    }
    if expander.observations_open == ObservationVisibility::Closed {
        return UnboundStepKind::Unknown;
    }
    context
        .observations
        .iter()
        .find(|obs| {
            let obs_name: &str = observation_name_text(&obs.name).into();
            obs_name == name.0
        })
        .map_or(UnboundStepKind::Unknown, UnboundStepKind::RuleObservation)
}

/// Collect recorded producer output steps for an observation.
pub(crate) fn observation_producer_steps(
    expander: &PackExpander<'_>,
    seen: &ContextObservation,
) -> Vec<StepNumber> {
    seen.producers
        .iter()
        .filter_map(|producer| {
            let key = ObservedOutputKey {
                rule: producer.rule,
                output: producer.output.clone(),
            };
            expander.observed.get(&key).copied()
        })
        .collect()
}

/// Build the constant [`OperatorCall::Rows`] step for a [`ContextTable`].
pub(crate) fn context_table_call(table: &ContextTable) -> OperatorCall {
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
    OperatorCall::Rows(SharedRows::from(RowsArguments {
        rows,
        columns: table.columns.clone(),
    }))
}

/// Intern a resolved relation descriptor into `expander.relations`.
pub(crate) fn intern_relation(
    expander: &mut PackExpander<'_>,
    name: RelationKeyRef<'_>,
    descriptor: RelationDescriptor,
) -> ResolvedRelation {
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
    ResolvedRelation {
        input,
        base_use: descriptor.base_use,
        shape: descriptor.shape,
    }
}

/// Describe a declared non-catalog relation or bound observation input, if `name` matches either.
pub(crate) fn describe_declared_or_bound(
    expander: &PackExpander<'_>,
    name: RelationKeyRef<'_>,
) -> Option<RelationDescriptor> {
    if let Some(decl) = expander
        .declared
        .iter()
        .find(|item| item.name.as_ref() == name.0)
    {
        return Some(RelationDescriptor {
            source: RelationSource::Declared,
            base_use: BaseUse::Declared(decl.name.clone()),
            shape: decl.shape.clone(),
        });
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
        return Some(RelationDescriptor {
            source: RelationSource::Observation(obs_id),
            base_use: BaseUse::Observation(obs_id),
            shape: Shape::from(columns),
        });
    }
    None
}

/// Build the projection `Select` keeping an observation's declared columns from one producer output.
pub(crate) fn producer_select(output: StepNumber, columns: &[ColumnName]) -> OperatorCall {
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
