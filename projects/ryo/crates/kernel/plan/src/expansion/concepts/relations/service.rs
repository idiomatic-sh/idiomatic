//! Relation lowering: context table calls, declared/bound descriptions, and interning.
use super::interface::RelationsServicePort;
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, PackExpander, ProducerSteps, RelationDescriptor,
    RelationKeyRef, ResolvedRelation, ShapeSlot, StepBinding, UnboundStepKind,
};
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::ContextObservation;
use crate::lower::types::ContextTable;
use crate::lower::types::RuleContext;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::RowsArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SharedRows;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::ObservationBindingId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RelationLookup;
use ryo_relations::description::types::HostedRelation;
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;

/// Intern a resolved relation descriptor into `expander.relations`.
fn intern_relation(
    expander: &mut PackExpander<'_>,
    name: RelationKeyRef<'_>,
    descriptor: RelationDescriptor,
) -> ResolvedRelation {
    let relation_key = RelationName::from(name.0.to_owned());
    let input = if let Some(&existing) = expander.relation_index.get(&relation_key) {
        existing
    } else {
        let next = RelationInput::from(
            ryo_table::table::types::Count::from(expander.relations.len()).ordinal(),
        );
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
fn describe_declared_or_bound(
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
            let binding: &str = item.name.as_ref();
            binding == name.0
        })
    {
        let obs_id = ObservationBindingId::from(
            ryo_table::table::types::Count::from(idx).checked_fit::<u32>()?,
        );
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

/// Resolve relation inputs against one catalog and the active pack's declarations.
#[derive(Debug)]
pub(super) struct RelationsService<C, I> {
    /// Supplies built-in relation identities, shapes and provenance.
    catalog: C,
    /// Shared with the expansion service.
    instruments: I,
}
impl<C: CatalogServicePort, I: Instruments> RelationsService<C, I> {
    /// Bind base resolution to the same catalog as inventory discovery.
    pub(super) const fn new(catalog: C, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }

    /// Build the admitted [`Shape`] for a built-in catalog relation.
    fn catalog_relation_shape(&self, relation: Relation) -> Shape {
        let columns: Vec<ShapeColumn> = self
            .catalog
            .columns(relation)
            .iter()
            .map(|&col| {
                let col_name: &str = self.catalog.column_name(col).into();
                ShapeColumn {
                    name: ColumnName::from(col_name.to_owned()),
                    kind: self.catalog.kind(col),
                }
            })
            .collect();
        Shape::from(columns)
    }

    /// Look up relation provenance and column shape across catalog, declared, hosted, and bound sources.
    fn describe_relation(
        &self,
        expander: &PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<RelationDescriptor, ExpandedFailure> {
        if let RelationLookup::Found(rel) = self.catalog.relation_named(NameRef::from(name.0)) {
            return Ok(RelationDescriptor {
                source: RelationSource::Catalog(rel),
                base_use: BaseUse::Catalog {
                    relation: rel,
                    scope: self.catalog.scope_of(rel),
                    form: self.catalog.fact_form(rel),
                },
                shape: self.catalog_relation_shape(rel),
            });
        }
        if let Some(descriptor) = describe_declared_or_bound(expander, name) {
            return Ok(descriptor);
        }
        if let Some((idx, host)) = expander
            .hosted
            .iter()
            .enumerate()
            .find(|(_, item)| item.name.as_ref() == name.0)
        {
            return Ok(self.describe_hosted(ShapeSlot(idx), host));
        }
        Err(ExpandedFailure::Lowering(
            PlanLoweringError::RelationArgument(WrittenText::from(name.0.to_owned())),
        ))
    }

    /// Describe one hosted relation's provenance, file columns, and admitted shape.
    fn describe_hosted(&self, index: ShapeSlot, host: &HostedRelation) -> RelationDescriptor {
        let host_num = HostedNumber::from(ryo_table::table::types::Count::from(index.0).ordinal());
        let mut file_cols = Vec::new();
        let mut columns = Vec::with_capacity(host.columns.len());
        for (col_idx, col) in host.columns.iter().enumerate() {
            let kind = self.catalog.host_cell_kind(col.kind);
            if kind == CellKind::File {
                file_cols.push(ColumnNumber::from(
                    ryo_table::table::types::Count::from(col_idx).ordinal(),
                ));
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
}

impl<C: CatalogServicePort + Send + Sync, I: Instruments> RelationsServicePort
    for RelationsService<C, I>
{
    /// Classify a step binding missing from local scope against bound and rule observations.
    fn classify_unbound_step<'a>(
        &self,
        expander: &PackExpander<'_>,
        context: &'a RuleContext,
        name: StepBinding<'_>,
    ) -> UnboundStepKind<'a> {
        if expander.bound_observations.iter().any(|item| {
            let binding: &str = item.name.as_ref();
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
                let obs_name: &str = obs.name.as_ref();
                obs_name == name.0
            })
            .map_or(UnboundStepKind::Unknown, UnboundStepKind::RuleObservation)
    }
    /// Collect recorded producer output steps for an observation.
    fn observation_producer_steps(
        &self,
        expander: &PackExpander<'_>,
        seen: &ContextObservation,
    ) -> ProducerSteps {
        ProducerSteps(
            seen.producers
                .iter()
                .filter_map(|producer| {
                    let key = ObservedOutputKey {
                        rule: producer.rule,
                        output: producer.output.clone(),
                    };
                    expander.observed.get(&key).copied()
                })
                .collect(),
        )
    }
    /// Build the constant [`OperatorCall::Rows`] step for a [`ContextTable`].
    fn context_table_call(&self, table: &ContextTable) -> OperatorCall {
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
    /// Build the projection `Select` keeping an observation's declared columns from one producer output.
    fn producer_select(&self, output: StepNumber, columns: &[ColumnName]) -> OperatorCall {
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
    fn file_inventory(&self) -> RelationLookup {
        self.catalog.relation_named(NameRef::from(
            crate::partition::constants::FILE_INVENTORY_NAME,
        ))
    }
    fn resolve_relation(
        &self,
        expander: &mut PackExpander<'_>,
        name: RelationKeyRef<'_>,
    ) -> Result<ResolvedRelation, ExpandedFailure> {
        let point = concat!(module_path!(), stringify!(::resolve_relation)).into();
        self.instruments.measure(point, || {
            let descriptor = self.describe_relation(expander, name)?;
            Ok(intern_relation(expander, name, descriptor))
        })
    }
}
